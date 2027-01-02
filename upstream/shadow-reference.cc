// The adapter supplies Blink tree-scope metadata for nested hosts.
// Each level has a shadow root, a container and a host for the next level.
#include <cassert>
#include <iostream>
#include <string>
#include <unordered_set>
#define DEFINE_STATIC_LOCAL(type, name, init) static type name init
#define DCHECK assert
using AtomicString = std::string;
template<class T> struct HashSet : std::unordered_set<T> {
  using std::unordered_set<T>::unordered_set;
  bool Contains(const T& key) const { return this->contains(key); }
};
namespace html_names {
struct Tag {
  const char* name;
  AtomicString LocalName() const { return name; }
};
#include "tags.inc"
}
struct GetRootNodeOptions {
  int state;
  bool hasComposed() const { return state != 0; }
  bool composed() const { return state == 2; }
};
struct Node {
  Node *parent = nullptr, *host = nullptr, *scope = nullptr, *document = nullptr;
  Node* parentNode() const { return parent; }
  Node* OwnerShadowHost() const { return host; }
  bool isConnected() const { return document; }
  Node& GetDocument() const { return *document; }
  bool IsInTreeScope() const { return scope; }
  Node& GetTreeScope() const { return *scope; }
  Node& RootNode() { return *this; }
  Node& TreeRoot() const;
  Node& ShadowIncludingRoot() const;
  Node* getRootNode(const GetRootNodeOptions*) const;
};
#include "blink.inc"
int main() {
  std::string tag;
  while (std::cin >> tag)
    std::cout << tag << ' ' << IsValidShadowHostName(tag) << '\n';
  for (int connected : {0,1}) {
    Node nodes[50];
    Node* doc = connected ? nodes : nullptr;
    nodes[0] = {nullptr, nullptr, doc, doc};
    nodes[1] = {nodes, nullptr, doc, doc};
    for (int i = 2; i < 50; i += 3) {
      nodes[i] = {nullptr, nodes+i-1, nodes+i, doc};
      nodes[i+1] = {nodes+i, nodes+i-1, nodes+i, doc};
      nodes[i+2] = {nodes+i+1, nodes+i-1, nodes+i, doc};
    }
    for (auto& n : nodes) {
      for (int i : {0,1,2}) {
        GetRootNodeOptions options{i};
        std::cout << (n.getRootNode(&options) - nodes) << '\n';
      }
    }
  }
}
