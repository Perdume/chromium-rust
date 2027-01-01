// Minimal input structures for the pinned controller methods and byte-count
// portion of FillPullIntoDescriptorFromQueue. No JS, byte copies or GC.
#include <algorithm>
#include <cassert>
#include <cstdio>
#include <limits>
#include <optional>
#include <random>

#define CHECK(x) assert(x)
#define DCHECK(x) assert(x)
#define CHECK_LT(x,y) assert((x)<(y))
namespace base {
struct Size { size_t n; size_t ValueOrDie() const { return n; } };
Size CheckSub(size_t a, size_t b) { assert(a>=b); return {a-b}; }
}
struct ReadableStream {
  enum State { kReadable, kClosed, kErrored } state_;
  bool locked;
  int GetStoredError(void*) const { return 1; }
  unsigned pending;
  static bool IsLocked(const ReadableStream* s) { return s->locked; }
  static unsigned GetNumReadRequests(const ReadableStream* s) { return s->pending; }
};
struct Queue { double n; double TotalSize() const { return n; } };
struct ReadableStreamDefaultController {
  const ReadableStream* controlled_readable_stream_;
  bool is_close_requested_, is_started_;
  double strategy_high_water_mark_;
  const Queue* queue_;
  std::optional<double> GetDesiredSize() const;
  static bool CanCloseOrEnqueue(const ReadableStreamDefaultController*);
  static bool ShouldCallPull(const ReadableStreamDefaultController*);
};
#include "controller.inc"
struct Bytes { size_t queue_total_size_; };
struct Buffer { bool IsDetached() const { return false; } } attached;
struct Descriptor { size_t byte_length, bytes_filled, minimum_fill, element_size; Buffer* buffer = &attached; };

void measure(Bytes* controller, Descriptor* pull_into_descriptor) {
#include "fill.inc"
  printf("%zu %d\n", total_bytes_to_copy_remaining, ready);
}

// Stand-ins for Blink state fields. The extracted methods select which
// shutdown action to run. These callbacks only record the selection.
struct WritableStreamDefaultController {
  double strategy_high_water_mark_;
  const Queue* queue_;
  static double GetDesiredSize(const WritableStreamDefaultController*);
  static bool GetBackpressure(const WritableStreamDefaultController*);
};
struct WritableStream {
  enum State { kWritable, kClosed, kErroring, kErrored } state;
  bool closing;
  WritableStreamDefaultController* controller;
  State GetState() const { return state; }
  bool IsErrored() const { return state == kErrored; }
  bool IsWritable() const { return state == kWritable; }
  bool IsClosingOrClosed() const { return closing || state == kClosed; }
  int GetStoredError(void*) const { return 2; }
  static bool CloseQueuedOrInFlight(WritableStream* s) { return s->closing; }
  WritableStreamDefaultController* Controller() const { return controller; }
};
struct WritableStreamDefaultWriter {
  WritableStream* owner_writable_stream_;
  std::optional<double> GetDesiredSizeInternal() const;
};
struct ScriptState { void* GetIsolate() const { return nullptr; } };
struct PipeToEngine {
  ScriptState* script_state_;
  ReadableStream* input;
  WritableStream* output;
  const char* decision = "pump";
  WritableStream* Destination() const { return output; }
  ReadableStream* Readable() const { return input; }
  void ReadableError(int) { decision = "input"; }
  void WritableError(int) { decision = "output"; }
  void ReadableClosed() { decision = "end"; }
  void WritableStartedClosed() { decision = "closed"; }
  bool CheckInitialState();
  bool ShouldWriteQueuedChunks() const;
};
#include "output.inc"

int main() {
  double inf = std::numeric_limits<double>::infinity();
  double sizes[] = {0, 0.1, 0.1 + 0.2, 0.3, 1, 1e90, inf};
  for(auto state : {ReadableStream::kReadable,ReadableStream::kClosed,ReadableStream::kErrored})
    for(int bits=0;bits<16;bits++) {
      ReadableStream s{state,bool(bits&1),unsigned(bits&2)};
      if (!s.locked && s.pending) continue;
      for(double hwm : sizes) for(double n : sizes) {
        Queue q{n};
        ReadableStreamDefaultController c{&s,bool(bits&4),bool(bits&8),hwm,&q};
        printf("%d %d %.17g %.17g %d\n",int(state),bits,hwm,n,c.ShouldCallPull(&c));
      }
    }
  std::mt19937_64 rng(0x8078159);
  for(int i=0;i<100000;i++){
    size_t unit=1u<<(rng()%4), len=unit*(1+rng()%1024);
    size_t min=unit*(1+rng()%(len/unit)), filled=rng()%min, count=rng()%(len*2);
    Bytes b{count};
    Descriptor d{len,filled,min,unit};
    printf("%zu %zu %zu %zu %zu ",count,len,filled,min,unit);
    measure(&b,&d);
  }
  ScriptState script;
  for(auto from : {ReadableStream::kReadable, ReadableStream::kClosed, ReadableStream::kErrored})
    for(auto to : {WritableStream::kWritable, WritableStream::kClosed,
                   WritableStream::kErroring, WritableStream::kErrored})
      for(bool closing : {false, true}) {
        if (closing && (to == WritableStream::kClosed || to == WritableStream::kErrored)) continue;
        for(double hwm : sizes) for(double n : sizes) {
          ReadableStream src{from,true,0};
          Queue queue{n};
          WritableStreamDefaultController c{hwm,&queue};
          WritableStream dest{to,closing,&c};
          WritableStreamDefaultWriter writer{&dest};
          PipeToEngine pipe{&script,&src,&dest};
          pipe.CheckInitialState();
          printf("%d %d %d %.17g %.17g %d ",int(from),int(to),closing,hwm,n,c.GetBackpressure(&c));
          if(auto d=writer.GetDesiredSizeInternal()) printf("%.17g ",*d);
          else printf("null ");
          printf("%s %d\n",pipe.decision,pipe.ShouldWriteQueuedChunks());
        }
      }
}
