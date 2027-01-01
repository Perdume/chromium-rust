// Adapt the pinned dispatcher to a light DOM path. Each node and the
// window have two capture and two non-capture callbacks. The harness
// supplies propagation flags and logs only callbacks selected by Blink.
#include <cassert>
#include <cstddef>
#include <iostream>
#include <vector>
#define DCHECK(expr) ((void)0)
#define DCHECK_EQ(x,y) assert((x)==(y))
using wtf_size_t = std::size_t;
enum EventDispatchContinuation { kContinueDispatching, kDoneDispatching };
struct Event;
struct NodeEventContext {
  int index;
  bool CurrentTargetSameAsTarget() const { return index == 0; }
  bool HandleLocalEvents(Event&) const;
};
struct Path : std::vector<NodeEventContext> {
  NodeEventContext GetWindowEventContext() const { return {int(size())}; }
};
struct Event {
  enum class PhaseType { kNone, kCapturingPhase, kAtTarget, kBubblingPhase };
  Path path;
  bool bubble, immediate, stopped = false;
  int stop_at, count = 0;
  PhaseType phase = PhaseType::kNone;
  bool capture_only = false, bubble_only = false;
  Path& GetEventPath() { return path; }
  void SetEventPhase(PhaseType p) { phase = p; }
  PhaseType eventPhase() const { return phase; }
  void SetFireOnlyCaptureListenersAtTarget(bool f) { capture_only = f; }
  void SetFireOnlyNonCaptureListenersAtTarget(bool f) { bubble_only = f; }
  bool FireOnlyCaptureListenersAtTarget() const { return capture_only; }
  bool FireOnlyNonCaptureListenersAtTarget() const { return bubble_only; }
  bool PropagationStopped() const { return stopped; }
  bool cancelBubble() const { return stopped; }
  bool bubbles() const { return bubble; }
};
struct RegisteredEventListener {
  bool capture;
  bool Capture() const { return capture; }
  bool ShouldFire(const Event&) const;
};
struct Node {
  Node& GetDocument() { return *this; }
  bool HasCaptureListener() const { return true; }
};
struct EventDispatcher {
  Node* node_;
  Event* event_;
  EventDispatchContinuation DispatchEventAtCapturing();
  void DispatchEventAtBubbling();
};
#include "dispatch.inc"
bool NodeEventContext::HandleLocalEvents(Event& e) const {
  for (int i = 0; i < 4; ++i) {
    if (!RegisteredEventListener{i >= 2}.ShouldFire(e)) continue;
    std::cout << ' ' << index * 16 + int(e.phase) * 4 + i;
    if (++e.count == e.stop_at) {
      e.stopped = true;
      if (e.immediate) break;
    }
  }
  return true;
}
int main() {
  Node node;
  for (int depth = 1; depth <= 16; ++depth) {
    for (bool bubble : {false, true}) {
      for (bool immediate : {false, true}) {
        for (int stop = 0; stop <= 4 * (depth+1); ++stop) {
          Event e;
          e.bubble = bubble;
          e.immediate = immediate;
          e.stop_at = stop;
          for (int i = 0; i < depth; ++i) e.path.push_back({i});
          std::cout << depth << ' ' << bubble << ' ' << immediate << ' ' << stop;
          EventDispatcher d{&node, &e};
          if (d.DispatchEventAtCapturing() == kContinueDispatching)
            d.DispatchEventAtBubbling();
          std::cout << '\n';
        }
      }
    }
  }
}
