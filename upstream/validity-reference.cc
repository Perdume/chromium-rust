// Data adapter for Blink html/forms. Other input types' constraints are
// inapplicable to select. Use tokens for the locale and custom messages.
#include <array>
#include <cstdio>
#include <string>
using String = std::string;
constexpr int IDS_FORM_VALIDATION_VALUE_MISSING_SELECT = 1;
struct Locale { String QueryString(int) const { return "missing"; } };
struct HTMLOptionElement {
  String text;
  bool selected;
  String value() const { return text; }
  bool Selected() const { return selected; }
  HTMLOptionElement* Get() const { return const_cast<HTMLOptionElement*>(this); }
};
struct Item {
  HTMLOptionElement* option;
  auto* Get() const { return option; }
};
template<class T> T* DynamicTo(HTMLOptionElement* value) { return value; }
struct ListedElement {
  String custom_validation_message_;
  bool TypeMismatch() const { return false; }
  bool StepMismatch() const { return false; }
  bool RangeUnderflow() const { return false; }
  bool RangeOverflow() const { return false; }
  bool TooLong() const { return false; }
  bool TooShort() const { return false; }
  bool PatternMismatch() const { return false; }
  bool HasBadInput() const { return false; }
  bool Valid() const;
  bool CustomError() const;
  String CustomValidationMessage() const;
  virtual bool ValueMissing() const = 0;
};
struct HTMLSelectElement : ListedElement {
  unsigned mask;
  std::array<HTMLOptionElement,2> options;
  bool IsMultiple() const { return mask & 1; }
  bool IsRequired() const { return mask & 2; }
  bool willValidate() const { return !(mask & 4); }
  unsigned size() const { return (mask >> 4) & 3; }
  Locale GetLocale() const { return {}; }
  const auto& GetOptionList() const { return options; }
  // Blink only consults the first list item for the placeholder rule.
  auto GetListItems() const {
    return std::array<Item,1>{Item{(mask & 64) ? nullptr : options[0].Get()}};
  }
  bool HasPlaceholderLabelOption() const;
  bool ValueMissing() const override;
  int selectedIndex() const;
  String validationMessage() const;
};
struct ValidityState {
  ListedElement* control_;
  bool valueMissing() const;
  bool customError() const;
  bool valid() const;
};
#include "validity.inc"

int main() {
  for (unsigned m = 0; m < 1024; ++m) {
    HTMLSelectElement s;
    s.mask = m;
    s.custom_validation_message_ = (m & 8) ? "custom" : "";
    s.options[0] = {(m & 128) ? "value" : "", bool(m & 256)};
    s.options[1] = {"", bool(m & 512)};
    ValidityState state{&s};
    auto message = s.validationMessage();
    std::putchar(state.valueMissing() | (state.customError() << 1) |
                 (state.valid() << 2) | (s.HasPlaceholderLabelOption() << 3) |
                 ((message == "custom") << 4) | ((message == "missing") << 5));
  }
}
