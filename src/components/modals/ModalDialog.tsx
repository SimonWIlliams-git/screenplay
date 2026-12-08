import React, { useEffect, useRef } from "react";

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

  useEffect(() => {
    const prevFocused = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    if (dialog && !dialog.contains(document.activeElement)) {
      dialog.focus({ preventScroll: true });
    }
    return () => {
      if (prevFocused && document.contains(prevFocused) && typeof prevFocused.focus === "function") {
        prevFocused.focus({ preventScroll: true });
      }
    };
  }, []);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab") return;
    const dialog = dialogRef.current;
    if (!dialog) return;

    const focusables = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
      (el) => !el.hasAttribute("disabled") && el.getClientRects().length > 0
    );
    if (focusables.length === 0) {
      e.preventDefault();
      dialog.focus();
      return;
    }

    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement as HTMLElement | null;

    if (e.shiftKey) {
      if (!active || active === first || !dialog.contains(active)) {
        e.preventDefault();
        last.focus();
      }
    } else if (!active || active === last || !dialog.contains(active)) {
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
