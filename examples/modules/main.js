import colors from "./colors.json" with { type: "json" };
import { contrast } from "./contrast.js";

const byId = id => document.getElementById(id);
const white = "#FFFFFF";
const buttons = colors.map(([name, hex], index) => {
  const button = document.createElement("button");
  const dot = document.createElement("i");
  dot.style.backgroundColor = hex;
  button.append(dot, name);
  button.onclick = () => choose(index);
  byId("choices").appendChild(button);
  return button;
});

function choose(index) {
  const [name, hex] = colors[index];
  const ratio = contrast(hex, white);
  byId("sample").style.backgroundColor = hex;
  byId("sample").style.color = white;
  byId("hex").textContent = hex + "  /  " + white;
  byId("ratio").textContent = ratio.toFixed(2) + " : 1";
  byId("result").textContent = ratio >= 4.5 ? "AA 기준 충족" : "AA 기준 미달";
  byId("count").textContent = (index + 1) + " / " + colors.length;
  buttons.forEach((b, i) => {
    b.className = i === index ? "selected" : "";
    b.setAttribute("aria-pressed", String(i === index));
  });
  document.title = name + " · 글자색 고르기";
}
choose(0);
