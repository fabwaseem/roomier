// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Checkbox as BaseCheckbox } from "@base-ui/react/checkbox";
import { Dialog as BaseDialog } from "@base-ui/react/dialog";
import { Select as BaseSelect } from "@base-ui/react/select";
import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";
import { Tooltip as BaseTooltip } from "@base-ui/react/tooltip";
import { CaretDown, Check, X } from "@phosphor-icons/react";
import type { ComponentProps, ReactElement, ReactNode } from "react";
import { shown } from "@/lib/system";

export const cx = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(" ");

const BUTTON = {
  primary: "h-8 px-3 bg-ink text-paper font-medium hover:bg-ink/88 active:bg-ink/75",
  mark: "h-8 px-3 bg-mark text-on-mark font-medium hover:bg-mark/90 active:bg-mark/80",
  plain: "h-7 px-2.5 border border-line bg-raised hover:bg-hover hover:border-line-2 active:bg-line/60",
  quiet: "h-7 px-2 hover:bg-hover active:bg-line/60",
};

interface ButtonProps extends ComponentProps<"button"> {
  look?: keyof typeof BUTTON;
  busy?: boolean;
}

export function Button({ look = "plain", busy, className, disabled, children, ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      {...rest}
      disabled={disabled || busy}
      aria-busy={busy || undefined}
      className={cx(
        "inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-sm text-sm transition-colors duration-100",
        "disabled:pointer-events-none disabled:opacity-45",
        BUTTON[look],
        className,
      )}
    >
      {children}
    </button>
  );
}

interface TipProps {
  text: ReactNode;
  keys?: string;
  side?: "top" | "bottom" | "left" | "right";
  children: ReactElement;
}

export function Tip({ text, keys, side = "bottom", children }: TipProps) {
  return (
    <BaseTooltip.Root>
      <BaseTooltip.Trigger render={children} />
      <BaseTooltip.Portal>
        <BaseTooltip.Positioner side={side} sideOffset={6} className="z-50">
          <BaseTooltip.Popup className="float flex max-w-80 items-center gap-2 rounded-sm bg-ink px-2 py-1 text-paper text-xs shadow-float">
            {text}
            {keys && <span className="figure opacity-70">{shown(keys)}</span>}
          </BaseTooltip.Popup>
        </BaseTooltip.Positioner>
      </BaseTooltip.Portal>
    </BaseTooltip.Root>
  );
}
export const TipProvider = BaseTooltip.Provider;

export function IconButton({
  label,
  keys,
  side,
  className,
  ...rest
}: ButtonProps & { label: string; keys?: string; side?: TipProps["side"] }) {
  return (
    <Tip text={label} keys={keys} side={side}>
      <Button look="quiet" aria-label={label} className={cx("w-7 px-0", className)} {...rest} />
    </Tip>
  );
}

interface CheckProps {
  checked: boolean;
  indeterminate?: boolean;
  disabled?: boolean;
  label: string;
  onChange: (v: boolean) => void;
  tabIndex?: number;
}

export function CheckBox({ checked, indeterminate, disabled, label, onChange, tabIndex }: CheckProps) {
  return (
    <BaseCheckbox.Root
      checked={checked}
      indeterminate={indeterminate}
      disabled={disabled}
      aria-label={label}
      tabIndex={tabIndex}
      onCheckedChange={(v) => onChange(v)}
      className={cx(
        "grid size-4 shrink-0 place-items-center rounded-sm border border-line-2 bg-paper transition-colors duration-100 hover:border-mark",
        "data-checked:border-mark data-checked:bg-mark data-indeterminate:border-mark data-disabled:opacity-40",
      )}
    >
      <BaseCheckbox.Indicator className="text-on-mark data-indeterminate:text-mark">
        {indeterminate ? <span className="block size-2 bg-mark" /> : <Check size={12} weight="bold" />}
      </BaseCheckbox.Indicator>
    </BaseCheckbox.Root>
  );
}

export function LabelledCheck({
  text,
  hint,
  ...rest
}: Omit<CheckProps, "label"> & { text: string; hint?: string }) {
  return (
    <div className="flex items-start gap-2.5">
      <span className="pt-px">
        <CheckBox label={text} {...rest} />
      </span>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a larger target for the checkbox beside it */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: the checkbox itself takes the keyboard */}
      <span onClick={() => !rest.disabled && rest.onChange(!rest.checked)}>
        {text}
        {hint && <span className="block text-ink-2 text-xs">{hint}</span>}
      </span>
    </div>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  label,
  onChange,
}: {
  value: T;
  options: { value: T; label: string; icon?: ReactNode }[];
  label: string;
  onChange: (v: T) => void;
}) {
  return (
    <ToggleGroup
      aria-label={label}
      value={[value]}
      onValueChange={(v) => {
        const next = v[0] as T | undefined;
        if (next) onChange(next);
      }}
      className="flex h-7 w-fit shrink-0 rounded-sm border border-line bg-margin p-px"
    >
      {options.map((o) => (
        <Toggle
          key={o.value}
          value={o.value}
          className="flex items-center gap-1.5 whitespace-nowrap rounded-xs px-2 text-ink-2 transition-colors duration-100 hover:text-ink data-pressed:bg-raised data-pressed:text-ink data-pressed:shadow-[0_0_0_1px_var(--line)]"
        >
          {o.icon}
          {o.label}
        </Toggle>
      ))}
    </ToggleGroup>
  );
}

export function Select<T extends string | number>({
  value,
  options,
  label,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  label: string;
  onChange: (v: T) => void;
}) {
  return (
    <BaseSelect.Root value={value} items={options} onValueChange={(v) => v !== null && onChange(v as T)}>
      <BaseSelect.Trigger
        aria-label={label}
        className="flex h-7 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-sm border border-line bg-raised px-2.5 hover:border-line-2 hover:bg-hover data-popup-open:border-line-2"
      >
        <BaseSelect.Value />
        <CaretDown size={12} className="text-ink-2" />
      </BaseSelect.Trigger>
      <BaseSelect.Portal>
        <BaseSelect.Positioner sideOffset={4} alignItemWithTrigger={false} className="z-50">
          <BaseSelect.Popup className="float menu">
            {options.map((o) => (
              <BaseSelect.Item key={o.value} value={o.value} className="menu-item">
                <BaseSelect.ItemText>{o.label}</BaseSelect.ItemText>
                <BaseSelect.ItemIndicator className="ml-auto">
                  <Check size={12} weight="bold" />
                </BaseSelect.ItemIndicator>
              </BaseSelect.Item>
            ))}
          </BaseSelect.Popup>
        </BaseSelect.Positioner>
      </BaseSelect.Portal>
    </BaseSelect.Root>
  );
}

export function Dialog({
  open,
  onClose,
  title,
  description,
  children,
  footer,
  width = "w-160",
  locked,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  width?: string;
  /** True while work is under way and closing would hide it. */
  locked?: boolean;
}) {
  return (
    <BaseDialog.Root open={open} onOpenChange={(o) => !o && !locked && onClose()}>
      <BaseDialog.Portal>
        <BaseDialog.Backdrop className="veil fixed inset-0 z-40" />
        <BaseDialog.Popup
          className={cx(
            "float fixed inset-0 z-40 m-auto flex h-fit max-h-[calc(100vh-72px)] max-w-[calc(100vw-48px)] flex-col rounded-md border border-line bg-raised shadow-float",
            width,
          )}
        >
          <header className="flex items-start gap-4 px-5 pt-4 pb-3">
            <div className="min-w-0 flex-1">
              <BaseDialog.Title className="font-semibold text-lg">{title}</BaseDialog.Title>
              {description && (
                <BaseDialog.Description render={<div />} className="mt-0.5 text-ink-2">
                  {description}
                </BaseDialog.Description>
              )}
            </div>
            {!locked && (
              <BaseDialog.Close
                render={<Button look="quiet" className="-mr-2 w-7 px-0" aria-label="Close" />}
              >
                <X size={16} />
              </BaseDialog.Close>
            )}
          </header>
          <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-4">{children}</div>
          {footer && (
            <footer className="flex items-center gap-2 border-line border-t px-5 py-3">{footer}</footer>
          )}
        </BaseDialog.Popup>
      </BaseDialog.Portal>
    </BaseDialog.Root>
  );
}

export function Meter({ value, label, className }: { value: number; label: string; className?: string }) {
  const v = Math.min(1, Math.max(0, Number.isFinite(value) ? value : 0));
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuenow={Math.round(v * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      className={cx("h-1.5 overflow-hidden bg-line", className)}
    >
      <div
        className="h-full origin-left bg-ink transition-transform duration-150"
        style={{ transform: `scaleX(${v})` }}
      />
    </div>
  );
}

/** Used for empty, failed and unavailable screens alike. */
export function Notice({
  title,
  children,
  actions,
}: {
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="grid h-full place-items-center bg-paper p-8">
      <div className="max-w-100">
        <h2 className="font-semibold text-lg">{title}</h2>
        {children && <div className="mt-1 text-ink-2 text-pretty">{children}</div>}
        {actions && <div className="mt-4 flex flex-wrap gap-2">{actions}</div>}
      </div>
    </div>
  );
}
