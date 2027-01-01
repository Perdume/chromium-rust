// Hash subset of Blink platform/loader/subresource_integrity.cc. The network
// process checks the response bytes before stripping a BOM or decoding UTF-8.
use base64::prelude::{BASE64_STANDARD, BASE64_STANDARD_NO_PAD, Engine as _};
use sha2::{Digest, Sha256, Sha384, Sha512};

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Algorithm {
    Sha256,
    Sha384,
    Sha512,
}

fn hashes(metadata: &str) -> impl Iterator<Item = (Algorithm, &str)> {
    metadata.split_ascii_whitespace().filter_map(|token| {
        let token = token.strip_prefix("sha")?;
        let token = token.strip_prefix('-').unwrap_or(token);
        let (size, rest) = token.split_once('-')?;
        let algorithm = match size {
            "256" => Algorithm::Sha256,
            "384" => Algorithm::Sha384,
            "512" => Algorithm::Sha512,
            _ => return None,
        };
        let digest = rest.split('?').next()?;
        (!digest.is_empty()
            && digest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/-_=".contains(&b)))
        .then_some((algorithm, digest))
    })
}

// Until message signatures are implemented, fail closed for signature
// metadata or a nonempty attribute with no supported algorithm.
pub fn supported(metadata: &str) -> bool {
    metadata.is_empty()
        || (!metadata
            .split_ascii_whitespace()
            .any(|s| s.starts_with("ed25519-"))
            && hashes(metadata).next().is_some())
}

pub fn verify(metadata: &str, bytes: &[u8]) -> bool {
    if metadata.is_empty() {
        return true;
    }
    if !supported(metadata) {
        return false;
    }
    let Some(strongest) = hashes(metadata).map(|(algorithm, _)| algorithm).max() else {
        return false;
    };
    let actual = match strongest {
        Algorithm::Sha256 => Sha256::digest(bytes).to_vec(),
        Algorithm::Sha384 => Sha384::digest(bytes).to_vec(),
        Algorithm::Sha512 => Sha512::digest(bytes).to_vec(),
    };
    hashes(metadata)
        .filter(|(algo, _)| *algo == strongest)
        .any(|(_, digest)| {
            let normalized = digest.replace('-', "+").replace('_', "/");
            BASE64_STANDARD
                .decode(&normalized)
                .or_else(|_| BASE64_STANDARD_NO_PAD.decode(&normalized))
                .is_ok_and(|expected| expected == actual)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD;
    #[test]
    fn strongest_algorithm_and_exact_response_bytes() {
        let data = b"\xef\xbb\xbfexport default 42";
        let a = format!("sha256-{}", BASE64_STANDARD.encode(Sha256::digest(data)));
        let b = format!(
            "sha-384-{}?extra",
            BASE64_URL_SAFE_NO_PAD.encode(Sha384::digest(data))
        );
        let c = format!("sha512-{}", BASE64_STANDARD.encode(Sha512::digest(data)));
        for metadata in [&a, &b, &c] {
            assert!(verify(metadata, data));
            assert!(!verify(metadata, &data[3..]));
        }
        assert!(verify(&format!("unknown-abc sha512-abc {c}"), data));
        assert!(!verify(&format!("{a} sha512-abc"), data));
        assert!(!verify(&format!("ed25519-abc {b}"), data));
        assert!(!verify("unsupported", data));
    }
}
