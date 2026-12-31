import { shallowRef, type Component } from "vue";
type Item = {
  label: string;
  icon: Component;
  run: () => unknown;
  hint?: string;
  disabled?: boolean;
  danger?: boolean;
  separator?: boolean;
};
export const popup = shallowRef<{
  x: number;
  y: number;
  items: Item[];
  back: () => void;
}>();
export function showMenu(e: MouseEvent, items: Item[], back?: () => void) {
  const anchor = e.currentTarget as HTMLElement;
  const rect = anchor.getBoundingClientRect();
  const keyboard = e.clientX === 0 && e.clientY === 0;
  popup.value = {
    x: keyboard ? rect.left : e.clientX,
    y: keyboard ? rect.bottom : e.clientY,
    items,
    back: back ?? (() => anchor.focus({ preventScroll: true })),
  };
}
