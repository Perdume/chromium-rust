// Only the call sites come from Blink. Trace document, root and view calls
// independently, including an absent root or layout view.
#include <cstdio>
#include <cstdint>
#define TRACE_EVENT0(category, name) ((void)0)
struct Element {
  bool restyle = false;
  void MarkSubtreeNeedsStyleRecalcForFontUpdates() { restyle = true; }
};
struct LayoutView {
  bool layout = false;
  void InvalidateSubtreeLayoutForFontUpdates() { layout = true; }
};
struct Document {
  Element root;
  LayoutView view;
  unsigned flags = 0;
  Element* documentElement() { return (flags & 2) ? &root : nullptr; }
  LayoutView* GetLayoutView() { return (flags & 4) ? &view : nullptr; }
  void ScheduleLayoutTreeUpdateIfNeeded() {}
};
struct StyleEngine {
  Document doc;
  bool fonts_need_update_ = false;
  Document& GetDocument() { return doc; }
  void InvalidateStyleAndLayoutForFontUpdates();
  void MarkFontsNeedUpdate();
};
#include "methods.inc"
int main() {
  StyleEngine engine;
  uint32_t state = 0xeca417;
  for (int i = 0; i < 65536; ++i) {
    state = state * 1664525u + 1013904223u;
    auto& doc = engine.doc;
    doc = {};
    doc.flags = state >> 29;
    if (doc.flags & 1) engine.MarkFontsNeedUpdate();
    else engine.InvalidateStyleAndLayoutForFontUpdates();
    std::putchar(doc.flags | (engine.fonts_need_update_ << 3) |
                 (doc.root.restyle << 4) | (doc.view.layout << 5));
  }
}
