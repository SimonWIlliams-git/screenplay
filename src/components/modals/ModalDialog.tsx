import React, { useEffect, useRef, useState } from "react";

interface ModalDialogProps {
  onClose: () => void;
  disableBackdropClose?: boolean;
  ariaLabel: string;
  backdropClassName?: string;
  dialogClassName?: string;
  style?: React.CSSProperties;
  children: React.ReactNode;
}

const FOCUSABLE_SELECTOR =
  'a[href], button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

export const ModalDialog: React.FC<ModalDialogProps> = ({
  onClose,
  disableBackdropClose = false,
  ariaLabel,
  backdropClassName = "modal-backdrop",
  dialogClassName = "modal",
  style,
  children,
}) => {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const [prevFocused] = useState<HTMLElement | null>(() =>
    typeof document !== "undefined" ? (document.activeElement as HTMLElement | null) : null
  );

  useEffect(() => {
    const dialog = dialogRef.current;
    if (dialog && !dialog.contains(document.activeElement)) {
      dialog.focus({ preventScroll: true });
    }
    return () => {
      if (
        prevFocused &&
        document.contains(prevFocused) &&
        (!dialog || !dialog.contains(prevFocused)) &&
        typeof prevFocused.focus === "function"
      ) {
        prevFocused.focus({ preventScroll: true });
      }
    };
  }, [prevFocused]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab") return;
    const dialog = dialogRef.current;
    if (!dialog) return;

    const ownedPopups: HTMLElement[] = [];
    const focusables: HTMLElement[] = [];
    const isVisibleFocusable = (el: HTMLElement) =>
      !el.hasAttribute("disabled") && el.getClientRects().length > 0;

    for (const el of Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR))) {
      if (!isVisibleFocusable(el)) continue;
      focusables.push(el);
      const controlledId = el.getAttribute("aria-controls");
      if (controlledId) {
        const popup = document.getElementById(controlledId);
        if (popup && !dialog.contains(popup) && !ownedPopups.includes(popup)) {
          ownedPopups.push(popup);
          for (const pEl of Array.from(popup.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR))) {
            if (isVisibleFocusable(pEl)) focusables.push(pEl);
          }
        }
      }
    }

    if (focusables.length === 0) {
      e.preventDefault();
      dialog.focus();
      return;
    }

    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement as HTMLElement | null;
    const isInsideScope = (node: Node | null) =>
      Boolean(node && (dialog.contains(node) || ownedPopups.some((p) => p.contains(node))));

    if (ownedPopups.length > 0 && active) {
      const idx = focusables.indexOf(active);
      if (idx !== -1) {
        e.preventDefault();
        const nextIdx = (idx + (e.shiftKey ? -1 : 1) + focusables.length) % focusables.length;
        focusables[nextIdx].focus();
        return;
      }
    }

    if (e.shiftKey) {
      if (!active || active === dialog || active === first || !isInsideScope(active)) {
        e.preventDefault();
        last.focus();
      }
    } else if (!active || active === last || !isInsideScope(active)) {
      e.preventDefault();
      first.focus();
    }
  };

  return (
    <div
      className={backdropClassName}
      onClick={() => {
        if (!disableBackdropClose) onClose();
      }}
    >
      <div
        ref={dialogRef}
        className={dialogClassName}
        style={style}
        role="dialog"
        aria-modal="true"
        aria-label={ariaLabel}
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        {children}
      </div>
    </div>
  );
};
