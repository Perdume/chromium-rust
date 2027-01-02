// Test adapter for the unmodified Blink traversal routine. Supply ordinary,
// assigned and fallback nodes, plus the host's separate shadow root.
#include <algorithm>
#include <iostream>
#include <vector>
struct Node {
  int id = 0;
  bool slot = false;
  Node* root = nullptr;
  std::vector<Node*> children, assigned;
  Node* firstChild() const { return children.empty() ? nullptr : children.front(); }
  Node* lastChild() const { return children.empty() ? nullptr : children.back(); }
  Node* GetShadowRoot() const { return root; }
  auto& AssignedNodes() const { return assigned; }
  Node* FirstAssignedNode() const { return assigned.front(); }
  Node* LastAssignedNode() const { return assigned.back(); }
};
using ShadowRoot = Node;
const Node* ToHTMLSlotElementIfSupportsAssignmentOrNull(const Node& node) {
  return node.slot ? &node : nullptr;
}
enum TraversalDirection { kTraversalDirectionForward, kTraversalDirectionBackward };
struct FlatTreeTraversal {
  static Node* TraverseChild(const Node&, TraversalDirection);
};
#include "blink.inc"

int main() {
  for (int k = 0; k < 81 * 16; ++k) {
    Node nodes[11];
    for (int i = 0; i <= 10; ++i) nodes[i].id = i;
    auto& host = nodes[1];
    host.root = &nodes[10];
    nodes[10].children = {&nodes[6], &nodes[7]};
    if (k & 8) std::reverse(nodes[10].children.begin(), nodes[10].children.end());
    int choices = k >> 4;
    for (int i = 2; i <= 5; ++i, choices /= 3) {
      host.children.push_back(&nodes[i]);
      if (int slot = choices % 3)
        nodes[5 + slot].assigned.push_back(&nodes[i]);
    }
    for (int i : {6, 7}) {
      auto& slot = nodes[i];
      slot.slot = true;
      if (k & (1 << (i - 6))) slot.children.push_back(&nodes[i+2]);
      if (k & 4) std::reverse(slot.assigned.begin(), slot.assigned.end());
    }
    nodes[0].children = {&host};
    std::cout << k;
    for (int i : {0, 1, 6, 7}) {
      for (auto dir : {kTraversalDirectionForward, kTraversalDirectionBackward}) {
        auto* result = FlatTreeTraversal::TraverseChild(nodes[i], dir);
        std::cout << ' ' << (result ? result->id : -1);
      }
    }
    std::cout << '\n';
  }
}
