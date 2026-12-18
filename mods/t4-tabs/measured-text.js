import { div } from "gpui-kit";
import { tip } from "./tip.js";
import { ui, zoom } from "./layout-settings.js";

const textStyle = (el, size, weight) => weight === "medium" ? el.text_size(ui(size)).font_medium() : el.text_size(ui(size)).font_normal();
const widthChanged = (view, key, id) => (size, cx) => {
  const width = size.width / zoom();
  // Only this run's layout measurements; never a preference or a character-count estimate.
  const widths = view[key] ??= {};
  if (widths[id] === width) return;
  widths[id] = width;
  cx.notify();
};

function measureText(view, id, label, { size = 12, weight = "normal" } = {}) {
  return textStyle(div().id(`text-measure-${id}`).absolute().top(0).left(0).h(0).overflow_hidden().whitespace_nowrap(), size, weight)
    .child(label).on_size_change(widthChanged(view, "nameW", id));
}

export function nameText(view, id, label, { size = 12, weight = "normal" } = {}) {
  // Ellipsis is inherited: the natural copy must be a sibling, never a child, of truncated text.
  return textStyle(div().id(`text-name-${id}`).relative().min_w(0), size, weight)
    .child(div().min_w(0).truncate().child(label))
    .on_size_change(widthChanged(view, "textW", id)).child(measureText(view, id, label, { size, weight }));
}

// An unmeasured name reads as whole; an icon or ellipsis is always hiding its name.
export function isTextCut(view, id, { shown = true } = {}) {
  return !shown || view.textW?.[id] + 0.5 < view.nameW?.[id];
}

export function measuredTooltip(view, t, id, label, trigger, { shown = true, ...options } = /** @type {{ shown?: boolean, action?: any, hint?: string, below?: boolean, delay?: number, off?: any }} */ ({})) {
  return isTextCut(view, id, { shown }) ? tip(view, t, id, label, trigger, options) : trigger;
}
