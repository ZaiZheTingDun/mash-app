import { useCallback, useLayoutEffect, useRef, useState, type RefObject } from "react";

// The probe follows the same font metrics as the rows. Observe both elements:
// wrapping filters can change the viewport without resizing the window.
export function usePickerViewport(baseHeight: number, rows: number) {
  const [probe, measure] = useState<HTMLDivElement | null>(null);
  const [size, setSize] = useState({
    width: 520, height: baseHeight * rows, rowHeight: baseHeight,
  });
  useLayoutEffect(() => {
    const viewport = probe?.parentElement;
    if (!probe || !viewport) return;
    const update = () => {
      const rowHeight = Math.ceil(parseFloat(getComputedStyle(probe).height));
      const { clientWidth, clientHeight } = viewport;
      setSize(previous => ({
        rowHeight: rowHeight || previous.rowHeight,
        width: clientWidth || previous.width,
        height: clientHeight || previous.height,
      }));
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(probe);
    observer.observe(viewport);
    return () => observer.disconnect();
  }, [probe]);
  return { ...size, measure };
}

// Keep keyboard selection in view across wrapping, font changes and grid reflow.
// A mouse hover or manual scroll alone should never snap the list to a row.
export function usePickerScroll(
  ref: RefObject<HTMLDivElement>, activeIndex: number, height: number, rowHeight: number, columns = 1,
) {
  const ensureVisible = useCallback((index: number) => {
    const el = ref.current;
    if (!el) return;
    // Grid rows start below the scroll area's top padding.
    const inset = parseFloat(getComputedStyle(el).paddingTop) || 0;
    const top = inset + Math.floor(index / columns) * rowHeight;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + rowHeight > el.scrollTop + el.clientHeight) {
      el.scrollTop = top + rowHeight - el.clientHeight;
    }
  }, [ref, columns, rowHeight]);

  const last = useRef({ height, rowHeight, columns });
  useLayoutEffect(() => {
    const prev = last.current;
    last.current = { height, rowHeight, columns };
    const el = ref.current;
    if (!el?.clientHeight || (prev.height === height && prev.rowHeight === rowHeight && prev.columns === columns)) return;
    const top = Math.floor(activeIndex / prev.columns) * prev.rowHeight;
    if (top + prev.rowHeight > el.scrollTop && top < el.scrollTop + prev.height) ensureVisible(activeIndex);
  }, [ref, activeIndex, height, rowHeight, columns, ensureVisible]);
  return ensureVisible;
}
