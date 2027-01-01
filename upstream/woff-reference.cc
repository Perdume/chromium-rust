// Reference only. The extracted ProcessGeneric prefix ends after overlap
// checks. Return raw table contents instead of parsing table-specific data.
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <random>
#include <vector>
#include <zlib.h>
#include "ots.h"

using Bytes = std::vector<uint8_t>;
static Bytes canonical;
static void put(Bytes& b, size_t at, uint32_t value) {
  for (int i = 0; i < 4; ++i) b.at(at+i) = value >> (24-8*i);
}
static void append(Bytes& b, uint32_t value) {
  b.resize(b.size()+4);
  put(b,b.size()-4,value);
}
ots::FontFile::~FontFile() = default;
#include "woff.inc"
  ots::Arena arena;
  for (auto t : tables) table_map[t.tag] = t;
  append(canonical,font->version);
  for (auto [tag,t] : table_map) {
    const uint8_t* p;
    size_t n;
    if (!GetTableData(data,t,arena,&n,&p)) return false;
    append(canonical,tag);
    append(canonical,n);
    canonical.insert(canonical.end(),p,p+n);
  }
  return true;
}
#include "process.inc"
} // namespace

struct Output : ots::OTSStream {
  size_t size() override { return 4000000; }
  bool WriteRaw(const void*,size_t) override { return false; }
  bool Seek(off_t) override { return false; }
  off_t Tell() const override { return 0; }
};

static void emit(const Bytes& b) {
  uint8_t data[4];
  for (int i=0;i<4;++i) data[i]=b.size()>>(24-8*i);
  if (fwrite(data,1,4,stdout)!=4 || fwrite(b.data(),1,b.size(),stdout)!=b.size()) std::abort();
}

int main() {
  std::mt19937 random(156);
  Output stream;
  ots::OTSContext context;
  ots::FontFile file;
  file.context=&context;
  for (int i=0; i<20000; ++i) {
    uint32_t count=2+random()%4;
    Bytes b(44+count*20);
    put(b,0,OTS_TAG('w','O','F','F'));
    put(b,4,i%3==0?0x10000:i%3==1?OTS_TAG('O','T','T','O'):OTS_TAG('t','r','u','e'));
    put(b,12,count<<16);
    uint32_t sfnt=12+count*16;
    for (uint32_t j=0;j<count;++j) {
      size_t pos=44+20*(count-1-j);
      Bytes raw(40+random()%125);
      for (auto& c:raw) c=random()%(j%2?256:3);
      sfnt+=ots::Round4(raw.size());
      uLongf n=compressBound(raw.size());
      Bytes packed(n);
      if (compress2(packed.data(),&n,raw.data(),raw.size(),1)!=Z_OK) return 1;
      packed.resize(n);
      auto& data=packed.size()<raw.size()?packed:raw;
      put(b,pos,OTS_TAG('t','s','t','A'+j));
      put(b,pos+4,b.size());
      put(b,pos+8,data.size());
      put(b,pos+12,raw.size());
      b.insert(b.end(),data.begin(),data.end());
      b.resize(ots::Round4(b.size()));
    }
    put(b,16,sfnt);
    for (int field:{24,36}) {
      if (random()%2) {
        uint32_t n=1+random()%30;
        b.resize(ots::Round4(b.size()));
        put(b,field,b.size());
        put(b,field+4,n);
        b.resize(b.size()+n,42);
      }
    }
    put(b,8,b.size());
    // Vary one framing field or a compressed payload. Keep all declared
    // lengths small and tags distinct, within both decoders' shared limits.
    switch (i%16) {
      case 0: b[0]=0; break;
      case 1: b[4]=0xff; break;
      case 2: b[11]^=1; break;
      case 3: b[15]=1; break;
      case 4: put(b,16,sfnt+4); break;
      case 5: put(b,24,28); break;
      case 6: put(b,36,80); break;
      case 7: put(b,48,44+count*20); break;
      case 8: b[51]^=1; break;
      case 9: put(b,52,0); break;
      case 10: b[44+count*20]=0; break;
      case 11: b.resize(12+random()%(b.size()-12)); put(b,8,b.size()); break;
    }
    ots::Font font(&file);
    canonical.clear();
    if (!ProcessWOFF(&file,&font,&stream,b.data(),b.size())) canonical.clear();
    emit(b);
    emit(canonical);
  }
}
