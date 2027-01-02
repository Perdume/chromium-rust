// Adapter for unmodified selection and reset functions in html/forms.
// Stub UI and autofill notifications. The list is flat and in tree order.
#include <array>
#include <cassert>
#include <cstdio>
#define DCHECK_EQ(a,b) assert((a)==(b))
#define TRACE_EVENT0(a,b) ((void)0)
using SelectOptionFlags = unsigned;
enum { kDontUpdateSelectedcontentFlag=1, kDeselectOtherOptionsFlag=2,
       kMakeOptionDirtyFlag=4 };
enum ResetReason { kOrdinary, kResetReasonSelectedOptionRemoved,
                   kResetReasonOptionInsertedOrRemoved };
enum class WebAutofillState { kNotFilled };
namespace html_names { constexpr int kSelectedAttr = 0; }
struct HTMLSelectElement;
struct HTMLOptionElement {
  HTMLSelectElement* owner;
  bool initial, disabled, is_selected_ = false, is_dirty_ = false;
  HTMLSelectElement* OwnerSelectElement() const { return owner; }
  bool IsDisabledFormControl() const { return disabled; }
  bool FastHasAttribute(int) const { return initial; }
  void SetSelectedState(bool state, bool = false) { is_selected_ = state; }
  void SetDirty(bool v) { is_dirty_ = v; }
  void UpdateMutationObserver(bool) {}
  bool Selected() const;
  void SetSelected(bool);
  void setSelectedForBinding(bool);
};
struct HTMLFormControlElementWithState {
  void ResetImpl() {}
};
struct HTMLSelectElement : HTMLFormControlElementWithState {
  std::array<HTMLOptionElement,3> list;
  HTMLOptionElement* last_on_change_option_ = nullptr;
  HTMLSelectElement* select_type_ = this;
  unsigned size_;
  bool multiple;
  auto& GetOptionList() const { return const_cast<HTMLSelectElement*>(this)->list; }
  bool IsMultiple() const { return multiple; }
  bool UsesMenuList() const { return !multiple && size_ <= 1; }
  HTMLOptionElement* item(unsigned index) {
    return index < list.size() ? &list[index] : nullptr;
  }
  bool DeselectItemsWithoutValidation(HTMLOptionElement* except) {
    bool changed = false;
    for (auto& option : list) {
      if (&option != except && option.Selected()) {
        option.SetSelectedState(false);
        changed = true;
      }
    }
    return changed;
  }
  void SetNeedsValidityCheck() {}
  void SetAutofillState(WebAutofillState) {}
  void UpdateAllSelectedcontentsSingle(HTMLOptionElement*) {}
  void UpdateAllSelectedcontentsMultiple() {}
  void DidSelectOption(HTMLOptionElement*, unsigned, bool) {}
  void NotifyFormStateChanged() {}
  void UpdateTextStyleAndContent() {}
  bool IsActive() { return false; }
  HTMLSelectElement& GetDocument() { return *this; }
  HTMLSelectElement* GetPage() { return this; }
  HTMLSelectElement& GetChromeClient() { return *this; }
  void DidChangeSelectionInSelectControl(HTMLSelectElement&) {}
  void ResetToDefaultSelection(ResetReason = kOrdinary);
  int selectedIndex() const;
  void setSelectedIndex(int);
  void OptionSelectionStateChanged(HTMLOptionElement*,bool);
  void SelectOption(HTMLOptionElement*,SelectOptionFlags,
                    WebAutofillState = WebAutofillState::kNotFilled);
  void ResetImpl();
};
#include "select.inc"

int main() {
  for (unsigned mask = 0; mask < 256; ++mask) {
    HTMLSelectElement select;
    select.size_ = mask & 128 ? 3 : 1;
    select.multiple = mask & 64;
    for (unsigned i = 0; i < 3; ++i)
      select.list[i] = {&select, bool(mask & (1 << i)), bool(mask & (8 << i))};
    for (int index = -1; index <= 3; ++index) {
      for (unsigned action = 0; action < 8; ++action) {
        select.ResetImpl();
        auto record = [&]() {
          unsigned state = 0;
          for (const auto& o : select.list)
            state = state * 4 + 2 * o.is_dirty_ + o.Selected();
          std::putchar((state << 2) | (select.selectedIndex() + 1));
        };
        record();
        select.setSelectedIndex(index);
        record();
        for (int i = 0; i < 3; ++i) {
          select.list[i].setSelectedForBinding(action & (1 << i));
          record();
        }
        select.ResetImpl();
        record();
      }
    }
  }
  return std::ferror(stdout) ? 1 : 0;
}
