// Run the two unmodified Blink decisions with a live view. Test every
// combination of state before and after UpdateStyleAndLayout.
#include <cstdio>
#include <vector>

struct ReadyProperty {
  enum State { kPending, kResolved };
  State state;
  State GetState() const { return state; }
};
struct FontFaceSet {
  bool is_loading_;
  ReadyProperty ready;
  ReadyProperty* ready_ = &ready;
  std::vector<int> loading_fonts_;
  bool ShouldSignalReady() const;
  void SetState(int bits) {
    is_loading_ = bits & 1;
    ready.state = bits & 2 ? ReadyProperty::kPending : ReadyProperty::kResolved;
    loading_fonts_.resize((bits & 4) != 0);
  }
};
enum class DocumentUpdateReason { kUnknown };
struct FontFaceSetDocument;
struct Document {
  FontFaceSetDocument* owner;
  bool View() { return true; }
  void UpdateStyleAndLayout(DocumentUpdateReason);
};
struct FontFaceSetDocument : FontFaceSet {
  Document doc{this};
  Document* GetDocument() { return &doc; }
  int mask, result = 0;
  bool should_fire_loading_event_ = false;
  void FireDoneEvent() { result |= 2; }
  void FireDoneEventIfPossible();
};
void Document::UpdateStyleAndLayout(DocumentUpdateReason) {
  owner->result |= 1;
  owner->SetState(owner->mask >> 3);
  owner->should_fire_loading_event_ = owner->mask & 64;
}
#include "ready.inc"
int main() {
  for (int n = 0; n < 128; ++n) {
    FontFaceSetDocument f;
    f.mask = n;
    f.SetState(n);
    f.FireDoneEventIfPossible();
    if (std::putchar(f.result) == EOF) return 1;
  }
}
