"""Local-only TLS server certificates for the isolated loopback integration test.
The public all-zero Ed25519 seed is for this test alone. Never install these
certificates in a system trust store or reuse them for real connections.
"""
from datetime import datetime, timezone
from ipaddress import ip_address
from pathlib import Path
from cryptography import x509
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding

def name(value):
    return x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, value)])

def certificate(subject, key, serial):
    return (x509.CertificateBuilder()
            .issuer_name(issuer)
            .subject_name(name(subject))
            .public_key(key.public_key())
            .serial_number(serial)
            .not_valid_before(datetime(2020, 1, 1, tzinfo=timezone.utc))
            .not_valid_after(datetime(2050, 1, 1, tzinfo=timezone.utc)))

def save(path, builder):
    signed = builder.sign(ca, algorithm=None)
    Path(__file__).with_name(path).write_bytes(signed.public_bytes(Encoding.PEM))

# Generate and discard the CA key. Only the test harness knows the leaf seed.
ca = Ed25519PrivateKey.generate()
label = 'chromium-rust loopback tests only'
issuer = name(label)
save('ca.pem', certificate(label, ca, 1).add_extension(
    x509.BasicConstraints(ca=True, path_length=0), critical=True))
leaf = Ed25519PrivateKey.from_private_bytes(bytes(32))
save('localhost.pem', certificate('localhost', leaf, 2)
     .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
     .add_extension(x509.SubjectAlternativeName([
         x509.DNSName('localhost'), x509.IPAddress(ip_address('127.0.0.1'))]), critical=False)
     .add_extension(x509.ExtendedKeyUsage([x509.ExtendedKeyUsageOID.SERVER_AUTH]), critical=False))
