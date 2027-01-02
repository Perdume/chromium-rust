// Adapter for Blink AppendToFormData implementations. Each line is the
// ordered list of text pairs contributed by one set of control states.
// Input strings in this matrix contain no delimiters.
#include <array>
#include <cstdio>
#include <initializer_list>
#include <string>
#include <strings.h>
using String = std::string;
struct AtomicString : String {
  bool null;
  AtomicString(const char* s = nullptr) : String(s ? s : ""), null(!s) {}
  bool IsNull() const { return null; }
};
String StrCat(std::initializer_list<String> parts) {
  String result;
  for (auto& part : parts) result += part;
  return result;
}
bool EqualIgnoringAsciiCase(const String& a, const String& b) {
  return strcasecmp(a.c_str(), b.c_str()) == 0;
}
namespace html_names { constexpr int kDirnameAttr = 0; }
struct FormData {
  String pairs;
  void AppendFromElement(const String& k, const String& v) {
    pairs += k + "=" + v + ";";
  }
  void AppendFromElement(const String& k, int v) {
    AppendFromElement(k, std::to_string(v));
  }
  FormData& Encoding() { return *this; }
  String GetName() const { return "UTF-8"; }
};
struct Control {
  AtomicString name, dir;
  const char* val;
  bool active, checked, rtl;
  const AtomicString& GetName() const { return name; }
  const AtomicString& FastGetAttribute(int) const { return dir; }
  String DirectionForFormData() const { return rtl ? "rtl" : "ltr"; }
  bool Checked() const { return checked; }
  bool IsActivatedSubmit() const { return active; }
  String Value() const { return val; }
  String ValueOrDefaultLabel() const { return val; }
};
struct Option {
  bool selected, disabled;
  const char* text;
  bool Selected() const { return selected; }
  bool IsDisabledFormControl() const { return disabled; }
  String value() const { return text; }
};
struct HTMLSelectElement : Control {
  std::array<Option,2> options;
  auto& GetOptionList() { return options; }
  void AppendToFormData(FormData&);
};
enum { kSubmit, kButton };
struct HTMLButtonElement : Control {
  int type_;
  bool is_activated_submit_;
  void AppendToFormData(FormData&);
};
struct InputType : Control {
  bool submit = false;
  bool IsSubmitInputType() const { return submit; }
  bool IsAutoDirectionalityFormAssociated() const { return true; }
  const Control& GetElement() const { return *this; }
  bool IsFormDataAppendable() const;
  void AppendToFormData(FormData&) const;
};
struct BaseCheckableInputType : InputType { void AppendToFormData(FormData&) const; };
struct HiddenInputType : InputType { void AppendToFormData(FormData&) const; };
struct SubmitInputType : InputType { void AppendToFormData(FormData&) const; };
struct ImageInputType : InputType {
  struct { int x() const { return 0; } int y() const { return 0; } } click_location_;
  bool IsFormDataAppendable() const;
  void AppendToFormData(FormData&) const;
};
#include "entries.inc"

int main() {
  for (unsigned m=0; m<4096; ++m) {
    FormData data;
    const unsigned active = m&3;
    auto setup = [&](Control& c, const char* key, const char* value, bool activated) {
      c.name = (m&4) ? key : "";
      c.val = value;
      c.checked = m&8;
      c.active = activated;
      c.dir = (m&16) ? "direction" : nullptr;
      c.rtl = m&32;
    };
    HTMLSelectElement list;
    setup(list, "k", "", false);
    list.options[0] = {bool(m&64), bool(m&128), "first"};
    list.options[1] = {bool(m&256), bool(m&512), "second"};
    list.AppendToFormData(data);
    HTMLButtonElement button;
    setup(button, "action", "send", active==1);
    button.type_ = (m&1024) ? kSubmit : kButton;
    button.is_activated_submit_ = button.active;
    button.AppendToFormData(data);
    auto append = [&](auto& input) {
      if (input.IsFormDataAppendable()) input.AppendToFormData(data);
    };
    BaseCheckableInputType box;
    setup(box, "k", "box", false);
    append(box);
    HiddenInputType hidden;
    setup(hidden, (m&2048) ? "_ChArSeT_" : "k", "hidden", false);
    append(hidden);
    SubmitInputType submit;
    setup(submit, "action", "go", active==2);
    submit.submit = true;
    append(submit);
    ImageInputType image;
    setup(image, "point", "", active==3);
    append(image);
    std::puts(data.pairs.c_str());
  }
}
