// Build only for differential tests. Include the pinned translation unit
// to exercise its private TripletDecode as well as its public converter.
#include <cstdio>
#include <fstream>
#include <iterator>
#include "woff2_dec.cc"

static void write_word(uint32_t value) {
  for (int shift : {24, 16, 8, 0}) {
    if (std::putchar((value >> shift) & 255) == EOF) std::exit(1);
  }
}

int main(int argc, char** argv) {
  for (int flag = 0; flag < 256; ++flag) {
    for (int a = 0; a < 256; ++a) {
      uint8_t f = flag;
      uint8_t in[] = {uint8_t(a), uint8_t(a * 73 + flag),
                      uint8_t(255 - a), uint8_t(a ^ flag)};
      woff2::Point point;
      size_t consumed;
      if (!woff2::TripletDecode(&f, in, sizeof(in), 1, &point, &consumed)) return 1;
      write_word(point.x);
      write_word(point.y);
      write_word(consumed);
    }
  }
  for (int i = 1; i < argc; ++i) {
    std::ifstream file(argv[i], std::ios::binary);
    std::string input{std::istreambuf_iterator<char>(file), {}};
    std::string sfnt;
    woff2::WOFF2StringOut out(&sfnt);
    if (input.empty() || !woff2::ConvertWOFF2ToTTF(
          reinterpret_cast<const uint8_t*>(input.data()), input.size(), &out)) {
      std::fprintf(stderr, "Could not decode %s\n", argv[i]);
      return 1;
    }
    write_word(input.size());
    if (std::fwrite(input.data(), 1, input.size(), stdout) != input.size()) return 1;
    write_word(out.Size());
    if (std::fwrite(sfnt.data(), 1, out.Size(), stdout) != out.Size()) return 1;
  }
}
