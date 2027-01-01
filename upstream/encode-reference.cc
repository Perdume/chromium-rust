// Narrow string and type adapters for the original Blink encoder selectors.
#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <random>
#include <string>

struct String : std::string {
  using std::string::string;
  bool IsNull() const { return false; }
  String ToAsciiLower() const {
    String copy = *this;
    for (auto& c : copy) if ('A' <= c && c <= 'Z') c += 'a' - 'A';
    return copy;
  }
};
bool EqualIgnoringAsciiCase(const String& a, const String& b) {
  return a.ToAsciiLower() == b.ToAsciiLower();
}
#include "mime.inc"
struct MIMETypeRegistry {
  static bool IsSupportedImageMIMETypeForEncoding(const String&);
};
struct ImageEncoderUtils {
  static const ImageEncodingMimeType kDefaultEncodingMimeType;
  static const char kDefaultRequestedMimeType[];
  static ImageEncodingMimeType ToEncodingMimeType(const String&);
  static bool ParseMimeType(const String&, ImageEncodingMimeType&);
  static String MimeTypeName(ImageEncodingMimeType);
};
struct ImageEncoder {
  static int ComputeJpegQuality(double);
};
#define DCHECK_GE(x,y) ((void)0)
#define DCHECK_LT(x,y) ((void)0)
#include "encode.inc"

int main() {
  const char* const types[] = {"image/jpeg","image/webp","image/png","image/jpg",
    "image/gif","image/jpeg;quality=1","image/x-png","text/plain","image/jpeg/",
    "image/bmp","image/webp;","image/avif","image/JPEG","image/WEBP"};
  std::mt19937_64 rng(46);
  for (int i=0; i<100000; ++i) {
    String type(types[rng()%std::size(types)]);
    for (auto& c : type)
      if (c >= 'a' && c <= 'z' && rng()%2) c -= 'a'-'A';
    double quality = std::bit_cast<double>(rng());
    if (i%3==1) quality = (int(rng()%15001)-2500)/10000.;
    if (i%3==2) quality = (rng()%100 + 0.5)/100.;
    String mime = ImageEncoderUtils::MimeTypeName(ImageEncoderUtils::ToEncodingMimeType(type));
    std::printf("%s %llu %s %d\n",type.c_str(),
      static_cast<unsigned long long>(std::bit_cast<uint64_t>(quality)),
      mime.c_str(),ImageEncoder::ComputeJpegQuality(quality));
  }
}
