// The layout's buttons, as T3's Button (`ui/button.tsx`); docs/internals/t3-tokens.md "Buttons" is the table this draws.
// The caller adds on_click (unless `act`), hover tracking for `hot`, stop() for the keyboard and tip() for a label.
import { div, svg } from "gpui-kit";
import { h_flex } from "gpui-base";
import { glow } from "./tip.js";
import { alpha } from "./color.js";
import { ui } from "./layout-settings.js";

// An outlined button's 1px border is inside its padding, as T3's `px-[calc(--spacing(3)-1px)]`.
const SIZES = {
  default: { h: 32, px: 12, gap: 8, text: 14, icon: 16, radius: 8 },
  sm: { h: 28, px: 10, gap: 6, text: 14, icon: 16, radius: 8 },
  compact: { h: 28, px: 8, gap: 4, text: 12, icon: 14, radius: 6 },
  xs: { h: 24, px: 8, gap: 4, text: 12, icon: 14, radius: 8 },
  micro: { h: 20, px: 6, gap: 4, text: 11, icon: 12, radius: 4 },
  tiny: { h: 16, px: 4, gap: 4, text: 11, icon: 12, radius: 4 },
};
// An icon-only button's icon, as T3's icon, icon-sm and icon-xs sizes.
const ICON = { default: 16, sm: 16, compact: 14, xs: 14, micro: 12, tiny: 12 };
export const DISABLED = 0.64;
export const keepPress = (_e, cx) => cx.stop_propagation();
// Within a group each button fills its own square; groups stand 8 apart (docs/internals/t3-tokens.md "Rules" P3).
export const GROUP_GAP = 4;

/** The radius a size draws, for the focus ring stop() draws over it. @param {string} [size] */
export const radiusOf = (size = "xs") => SIZES[size].radius;

// A share of the text color, so light and dark themes get the same weight: on chrome T3's accent and pressed toggle, on a card
// or popover the file tree rows'. A tab takes `raised`, as T3's tab close.
/** A ghost's fill on `surface`, hovered or `on`; null on a row. For what isn't a button but lights as one (a tab). */
export const tint = (t, surface, on) => surface === "row" ? null : surface === "tab" ? t.raised
  : alpha(t.foreground, surface === "chrome" ? (on ? "12" : "0a") : (on ? "1f" : "12"));

/**
 * @param {any} t the theme
 * @param {string} id
 * @param {{ variant?: "primary" | "outline" | "danger" | "ghost" | "plain", size?: keyof typeof SIZES, surface?: "chrome" | "card" | "row" | "tab",
 *   text?: string, icon?: string, iconSize?: number, wide?: boolean, label?: string, color?: string, hot?: boolean, on?: boolean, disabled?: boolean,
 *   act?: (cx: any) => void }} [o]
 *   `icon` alone draws a square button; `label` is what assistive tech reads (else `text`); `iconSize` else the size's own.
 *   `wide`: padded as with words though there are none, for children the caller chains after.
 *   `color` a ghost's or plain's color in every state; `hot` lit as hovered, as an svg takes no hover style; `on` pressed or its popup open.
 */
export function button(t, id, { variant = "ghost", size = "xs", surface = "chrome", text, icon, iconSize, wide = false, label, color, hot = false, on = false, disabled = false, act } = {}) {
  on = on && !disabled;
  const s = SIZES[size], filled = variant !== "ghost" && variant !== "plain", lit = variant === "plain" || (!disabled && (hot || on));
  // primary's border is its fill: drawn, a disabled one's faded edge shows lighter than its faded fill.
  const ruled = filled && variant !== "primary";
  // A button with words grows with the text; an icon-only one keeps its square.
  const el = h_flex().id(id).h(text || wide ? ui(s.h) : s.h).flex_none().items_center().justify_center().rounded(s.radius).text_size(ui(s.text)).font_medium()
    .when(Boolean(text) || wide, (b) => b.px(ruled ? s.px - 1 : s.px).gap(s.gap)).when(!text && !wide, (b) => b.w(s.h))
    .when(ruled, (b) => b.border_1().border_color(t.input))
    .when(filled, (b) => b.bg(variant === "primary" ? t.solid : t.raised)
      .text_color(variant === "primary" ? t.solid_foreground : variant === "danger" ? t.ansi1 : t.foreground)
      .when(!disabled, (h) => h.hover((st) => st.opacity(0.9))))
    .when(!filled, (b) => b.text_color(color ?? (lit ? t.foreground : t.dim)).when(on && surface !== "row", (h) => h.bg(tint(t, surface, true)))
      .when(!disabled && !on && surface !== "row", (h) => h.hover((st) => st.bg(tint(t, surface, false)))))
    .when(disabled, (b) => b.opacity(DISABLED))
    .role("button").accessibility_label(label ?? text)
    .when(Boolean(act) && !disabled, (b) => b.cursor_pointer().on_click((_e, cx) => act(cx)));
  return el.when(Boolean(icon), (b) => b.child(svg(icon).size(iconSize ?? (text ? s.icon : ICON[size])).flex_none()))
    .when(Boolean(text), (b) => b.child(text));
}

/**
 * A ghost icon button on a card (or a `surface` bar): hovering lights its icon, as an svg takes no hover style; a press stops here.
 * `press(e)` sees the press first, where a menu hangs. The caller adds stop() and tip().
 * @param {any} view @param {any} t @param {string} id
 * @param {{ icon: string, label: string, act: (cx: any) => void, press?: (e: any) => void, on?: boolean, disabled?: boolean, color?: string, size?: keyof typeof SIZES, iconSize?: number, surface?: "chrome" | "card" }} o
 */
export function ghostButton(view, t, id, { icon, label, act, press, on = false, disabled = false, color, size = "xs", iconSize, surface = "card" }) {
  return button(t, id, { icon, iconSize, label, on, disabled, color, size, surface, hot: view.hot === id })
    .on_mouse_down("left", (e, cx) => { cx.stop_propagation(); if (!disabled) press?.(e); })
    .when(!disabled, (el) => el.on_hover(glow(view, id)).on_click((_e, cx) => { cx.stop_propagation(); act(cx); }));
}

// As T3's header Group of outline buttons, each half 1 less inside as the group draws the outline.
const SPLIT = { h: 24, main: 24, more: 23 };

/**
 * T3's split control (OpenInPicker) as T3 draws it in a bar: one outline round both halves and the hovered half filling alone.
 * `main` and `more` add each half's children and behaviour; the caller tracks `hot`, as svg takes no hover style.
 * `disabled` fades the whole control.
 * @param {any} t @param {{ id: string, mainId: string, moreId: string, chevron: string, surface?: "chrome" | "card",
 *   wide?: boolean, hot?: "main" | "more" | null, on?: boolean, disabled?: boolean, label?: string, moreLabel?: string }} o
 * @param {(el: any) => any} main @param {(el: any) => any} more
 */
export function split(t, { id, mainId, moreId, chevron, surface = "card", wide = false, hot = null, on = false, disabled = false, label, moreLabel }, main, more) {
  const tall = wide ? ui(SPLIT.h) : SPLIT.h, h = tall - 2;
  const half = (hid, name, key) => h_flex().id(hid).h(h).items_center().role("button").accessibility_label(name)
    .when(!disabled, (el) => el.cursor_pointer())
    .when(!disabled && (hot === key || (on && key === "more")), (el) => el.bg(tint(t, surface, on && key === "more")));
  return h_flex().id(id).h(tall).min_w(0).items_center().rounded(8).cursor_default().flex_none().border_1().border_color(t.input)
    .when(disabled, (g) => g.opacity(DISABLED))
    .child(main(half(mainId, label, "main").rounded_l(7)
      .when(wide, (el) => el.flex_none().pl(5).pr(7).gap(4))
      .when(!wide, (el) => el.w(SPLIT.main).flex_none().justify_center())))
    .child(div().id(`${id}-rule`).w(1).h(h).flex_none().bg(t.input))
    .child(more(half(moreId, moreLabel, "more").w(SPLIT.more).flex_none().justify_center().rounded_r(7)
      .child(svg(chevron).size(16).flex_none().text_color(on || hot === "more" ? t.foreground : t.dim))));
}
