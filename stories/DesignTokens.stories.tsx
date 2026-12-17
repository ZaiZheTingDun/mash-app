import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import spacing from "../src/styles/tokens/spacing.css?raw";
import radius from "../src/styles/tokens/radius.css?raw";
import sizing from "../src/styles/tokens/sizing.css?raw";
import "./tokens.css";

const meta = {
  id: "design-tokens",
  title: "设计基础/Design Tokens",
  parameters: { controls: { disable: true } },
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

// Read the rendered sample after the decorator applies the root theme and scale.
function Sample({ token, style, metric, children }: {
  token: string;
  style: CSSProperties;
  metric: "type" | "color" | "length";
  children?: ReactNode;
}) {
  const sample = useRef<HTMLSpanElement>(null);
  const output = useRef<HTMLOutputElement>(null);
  useEffect(() => {
    if (!sample.current || !output.current) return;
    const css = getComputedStyle(sample.current);
    if (metric === "type") {
      output.current.value = `${css.fontSize} / ${css.lineHeight} · ${css.fontWeight}`;
    } else {
      output.current.value = metric === "color" ? css.backgroundColor : css.getPropertyValue(token).trim();
    }
  });

  return (
    <div className="token-sample">
      <span className="token-example" ref={sample} style={style}>{children}</span>
      <code>{token}</code>
      <output ref={output} />
    </div>
  );
}

const roles = [
  ["title", "运行设置", "bold"],
  ["heading", "开始任务", "semibold"],
  ["subtitle", "运行完当前轮次后停止", "regular"],
  ["body", "主题与外观", "regular"],
  ["label", "选择队伍", "medium"],
  ["caption", "选择界面主题颜色", "regular"],
  ["meta", "任意从者 · 指令卡", "regular"],
  ["micro", "支援", "bold"],
];

export const Typography: Story = {
  name: "文字排版",
  render: () => (
    <section className="token-sheet">
      <h1>文字排版</h1>
      <p>在顶部切换字号，比较中文、数字和英文的显示效果。右侧依次为字号、行高和字重。</p>
      {roles.map(([role, text, weight]) => (
        <Sample key={role} token={`--mash-text-${role}-size`} metric="type" style={{
          fontSize: `var(--mash-text-${role}-size)`,
          lineHeight: `var(--mash-text-${role}-line, var(--mash-leading-normal))`,
          fontWeight: `var(--mash-weight-${weight})`,
        }}>{text}</Sample>
      ))}
      <Sample token="--mash-text-body-strong-weight" metric="type" style={{
        fontSize: "var(--mash-text-body-size)", lineHeight: "var(--mash-text-body-line)",
        fontWeight: "var(--mash-text-body-strong-weight)",
      }}>主题与外观 · 强调</Sample>
      <h2>字体与数字</h2>
      <Sample token="--mash-font-numeric" metric="type" style={{
        fontFamily: "var(--mash-font-numeric)", fontVariantNumeric: "tabular-nums",
      }}>WAVE 01 / TURN 03</Sample>
      <Sample token="--mash-font-decorative" metric="type" style={{
        fontFamily: "var(--mash-font-decorative)", fontSize: "var(--mash-text-title-size)",
      }}>Mash · Battle</Sample>
      <Sample token="--mash-font-log" metric="type" style={{
        fontFamily: "var(--mash-font-log)", fontSize: "var(--mash-text-label-size)",
      }}>12:00:15 任务开始</Sample>
    </section>
  ),
  play: async ({ canvasElement, globals }) => {
    const title = canvasElement.querySelector(".token-example");
    if (!title) throw new Error("未找到标题示例");
    const scale = Number(globals.fontScale) / 100;
    const css = getComputedStyle(title);
    await expect(parseFloat(css.fontSize)).toBeCloseTo(24 * scale);
    await expect(parseFloat(css.lineHeight)).toBeCloseTo(33 * scale);
  },
};

const colorGroups = {
  "主题与交互": ["accent-default", "accent-hover", "accent-pressed", "state-selected", "surface-selected", "border-focus"],
  "背景与文字": ["background-base", "surface-default", "border-default", "text-primary", "text-secondary", "text-muted"],
  "状态提示": ["status-info", "status-success", "status-warning", "status-danger", "task-stop", "task-stop-disabled"],
  "指令卡": ["card-buster", "card-arts", "card-quick"],
};

export const Colors: Story = {
  name: "配色与指令卡",
  render: () => (
    <section className="token-sheet">
      <h1>配色与指令卡</h1>
      <p>切换紫色、蓝色和香槟金，观察选中状态随主题变化。指令卡保留红、蓝、绿三种颜色。</p>
      {Object.entries(colorGroups).map(([group, names]) => (
        <section key={group}>
          <h2>{group}</h2>
          <div className="token-grid">
            {names.map(name => <Sample key={name} token={`--mash-color-${name}`} metric="color"
              style={{ backgroundColor: `var(--mash-color-${name})` }} />)}
          </div>
        </section>
      ))}
    </section>
  ),
};

// Derive the ordered inventory from the actual CSS. Values always come from the theme.
function LengthGroup({ title, source, kind }: {
  title: string;
  source: string;
  kind: "space" | "radius" | "size";
}) {
  const names = source.match(/--mash-[\w-]+(?=\s*:)/g) ?? [];
  return (
    <section>
      <h2>{title}</h2>
      <div className={`token-grid token-${kind}`}>
        {names.map(name => <Sample key={name} token={name} metric="length"
          style={kind === "radius" ? { borderRadius: `var(${name})` } : { width: `var(${name})` }} />)}
      </div>
    </section>
  );
}

export const Dimensions: Story = {
  name: "间距、圆角与控件尺寸",
  render: () => (
    <section className="token-sheet">
      <h1>间距、圆角与控件尺寸</h1>
      <p>色条表示实际长度。字号变化时，这些基础尺寸保持不变，控件仍可随内容扩展。</p>
      <LengthGroup title="控件尺寸" source={sizing} kind="size" />
      <LengthGroup title="圆角" source={radius} kind="radius" />
      <LengthGroup title="间距" source={spacing} kind="space" />
    </section>
  ),
};
