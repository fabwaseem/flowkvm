import { tn } from "@/lib/i18n";
// Windows 11 style controls: the visual language of the Settings app, tuned to FlowKVM.
import { ArrowDown01Icon, Cancel01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { cva, type VariantProps } from "class-variance-authority";
import { Dialog as D, DropdownMenu as M, Switch as SwitchPrimitive } from "radix-ui";
import * as React from "react";
import { cn } from "@/lib/utils";

export type Icon = React.ComponentProps<typeof HugeiconsIcon>["icon"];

/* ───────────────────────────── Settings search ───────────────────────────── */

/** What the settings search box holds ("" = show everything). */
export const SearchContext = React.createContext("");

/** The visible words of a title or description (strings only). */
function words(...parts: unknown[]): string {
  return parts
    .map((p) => (typeof p === "string" ? tn(p) + " " + p : ""))
    .join(" ")
    .toLowerCase();
}

/** Whether every word of the search appears in the text. */
export function matchesSearch(query: string, text: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return q.split(/\s+/).every((w) => text.includes(w));
}

/** "All PCs": the option is set on the PC that shares its keyboard and mouse, and the PCs it
 * controls follow it. */
export function BothPcsTag() {
  return (
    <Tag tone="accent" className="ml-2 align-middle">
      <span title={tn("Set on the PC that shares its keyboard and mouse; the PCs it controls follow it.")}>{tn("All PCs")}</span>
    </Tag>
  );
}

/** "Synced": the option stays the same on every connected PC; change it on any of them. */
export function SyncedTag() {
  return (
    <Tag tone="accent" className="ml-2 align-middle">
      <span title={tn("Stays the same on every connected PC: change it on any of them and the others follow.")}>{tn("Synced")}</span>
    </Tag>
  );
}

export function Ico({ icon, size = 16, className, strokeWidth = 1.7 }: { icon: Icon; size?: number; className?: string; strokeWidth?: number }) {
  return <HugeiconsIcon icon={icon} size={size} strokeWidth={strokeWidth} className={cn("shrink-0", className)} />;
}

/* ───────────────────────────── Buttons ───────────────────────────── */

const buttonVariants = cva(
  "relative inline-flex select-none items-center justify-center gap-2 whitespace-nowrap rounded-[var(--radius-control)] text-body transition-[background-color,color,border-color] duration-100 disabled:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        accent:
          "bg-accent text-on-accent font-semibold hover:bg-accent-hover active:bg-accent-press active:text-on-accent/80 shadow-[inset_0_-1px_0_rgba(0,0,0,0.14)] disabled:bg-fg/10 disabled:text-fg-4 disabled:shadow-none",
        standard:
          "bg-control text-fg border border-control-stroke shadow-[inset_0_-1px_0_var(--control-stroke-bottom)] hover:bg-control-hover active:bg-control-press active:text-fg-2 disabled:text-fg-4",
        subtle: "text-fg hover:bg-subtle-hover active:bg-subtle-press active:text-fg-2 disabled:text-fg-4",
        danger:
          "bg-danger-fill text-white font-semibold hover:brightness-110 active:brightness-95 disabled:bg-fg/10 disabled:text-fg-4",
      },
      size: {
        default: "h-8 px-3 min-w-[96px]",
        compact: "h-7 px-2.5 text-caption min-w-0",
        large: "h-10 px-5 min-w-[120px]",
        icon: "h-8 w-8 min-w-0 p-0",
      },
    },
    defaultVariants: { variant: "standard", size: "default" },
  },
);

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof buttonVariants> {}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(({ className, variant, size, type = "button", ...p }, ref) => (
  <button ref={ref} type={type} className={cn(buttonVariants({ variant, size }), className)} {...p} />
));
Button.displayName = "Button";

/* ───────────────────────────── Toggle switch ───────────────────────────── */

export function Toggle({
  checked,
  onChange,
  disabled,
  label,
  showState = true,
  ...p
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  label?: string;
  showState?: boolean;
} & Omit<React.ComponentProps<typeof SwitchPrimitive.Root>, "onChange" | "checked">) {
  return (
    <span className="inline-flex items-center gap-3">
      {showState && <span className={cn("w-7 text-right text-body", disabled ? "text-fg-4" : "text-fg")}>{checked ? "On" : "Off"}</span>}
      <SwitchPrimitive.Root
        checked={checked}
        onCheckedChange={onChange}
        disabled={disabled}
        aria-label={tn(label)}
        className={cn(
          "group relative inline-flex h-5 w-10 shrink-0 items-center rounded-full border transition-colors duration-150",
          "border-control-strong bg-control/50 hover:bg-subtle-hover",
          "data-[state=checked]:border-accent data-[state=checked]:bg-accent data-[state=checked]:hover:bg-accent-hover",
          "disabled:border-fg-4 disabled:opacity-60 disabled:data-[state=checked]:bg-fg-4",
        )}
        {...p}
      >
        <SwitchPrimitive.Thumb
          className={cn(
            "block h-3 w-3 rounded-full bg-fg-2 transition-all duration-150 ease-out",
            "translate-x-[3px] group-hover:h-[14px] group-hover:w-[14px] group-hover:translate-x-[2px] group-active:w-[17px]",
            "data-[state=checked]:translate-x-[23px] data-[state=checked]:bg-on-accent data-[state=checked]:group-hover:translate-x-[22px] data-[state=checked]:group-active:translate-x-[19px]",
          )}
        />
      </SwitchPrimitive.Root>
    </span>
  );
}

/* ───────────────────────────── Text inputs ───────────────────────────── */

export const TextBox = React.forwardRef<HTMLInputElement, React.InputHTMLAttributes<HTMLInputElement>>(({ className, ...p }, ref) => (
  <input
    ref={ref}
    spellCheck={false}
    className={cn(
      "h-8 w-full rounded-[var(--radius-control)] border border-control-stroke bg-control px-2.5 text-body text-fg outline-none",
      "shadow-[inset_0_-1px_0_var(--input-line)] placeholder:text-fg-3 hover:bg-control-hover",
      "focus:bg-solid focus:shadow-[inset_0_-2px_0_var(--accent-text)] focus-visible:outline-none disabled:text-fg-4 disabled:shadow-none",
      className,
    )}
    {...p}
  />
));
TextBox.displayName = "TextBox";

/** Number field that commits on Enter/blur (settings apply immediately, not per keystroke). */
export function NumberBox({
  value,
  onCommit,
  min,
  max,
  suffix,
  className,
}: {
  value: number;
  onCommit: (v: number) => void;
  min?: number;
  max?: number;
  suffix?: string;
  className?: string;
}) {
  const [text, setText] = React.useState(String(value));
  React.useEffect(() => setText(String(value)), [value]);
  const commit = () => {
    let n = parseInt(text, 10);
    if (!Number.isFinite(n)) n = value;
    if (min !== undefined) n = Math.max(min, n);
    if (max !== undefined) n = Math.min(max, n);
    setText(String(n));
    if (n !== value) onCommit(n);
  };
  return (
    <div className={cn("relative w-[140px]", className)}>
      <TextBox
        inputMode="numeric"
        value={text}
        className={cn("tabular", suffix && "pr-9")}
        onChange={(e) => setText(e.target.value.replace(/[^0-9]/g, ""))}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") (e.target as HTMLInputElement).blur();
          if (e.key === "Escape") setText(String(value));
        }}
      />
      {suffix && <span className="pointer-events-none absolute top-1.5 right-2.5 text-body text-fg-3">{suffix}</span>}
    </div>
  );
}

/** ComboBox look over a native select (keyboard and accessibility for free). */
export function Select({
  value,
  onChange,
  options,
  className,
  disabled,
}: {
  value: string;
  onChange: (v: string) => void;
  options: { value: string; label: string }[];
  className?: string;
  disabled?: boolean;
}) {
  return (
    <div className={cn("relative w-[220px]", className)}>
      <select
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
        className="h-8 w-full appearance-none rounded-[var(--radius-control)] border border-control-stroke bg-control pr-8 pl-2.5 text-body text-fg shadow-[inset_0_-1px_0_var(--control-stroke-bottom)] outline-none hover:bg-control-hover disabled:text-fg-4 [&>option]:bg-solid [&>option]:text-fg"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      <Ico icon={ArrowDown01Icon} size={14} className="pointer-events-none absolute top-[9px] right-2.5 text-fg-2" />
    </div>
  );
}

/* ───────────────────────────── Settings cards ───────────────────────────── */

export function SettingsCard({
  icon,
  title,
  description,
  children,
  onClick,
  className,
  disabled,
  keywords,
  both,
  synced,
}: {
  icon?: Icon | React.ReactNode;
  title: React.ReactNode;
  description?: React.ReactNode;
  children?: React.ReactNode;
  onClick?: () => void;
  className?: string;
  disabled?: boolean;
  /** More words the settings search finds this by. */
  keywords?: string;
  /** Works across PCs (shows the "Both PCs" tag). */
  both?: boolean;
  /** Kept the same on every connected PC (shows the "Synced" tag). */
  synced?: boolean;
}) {
  const query = React.useContext(SearchContext);
  if (!matchesSearch(query, words(title, description, keywords, both ? "all pcs both" : "", synced ? "synced sync all pcs" : ""))) return null;
  const Comp = onClick ? "button" : "div";
  return (
    <Comp
      onClick={onClick}
      disabled={onClick ? disabled : undefined}
      className={cn(
        "surface-card flex min-h-[68px] w-full items-center gap-4 px-4 py-3 text-left",
        onClick && "transition-colors hover:bg-card-hover active:bg-control-press",
        disabled && "opacity-60",
        className,
      )}
    >
      {icon && <span className="flex w-5 shrink-0 justify-center text-fg">{isIcon(icon) ? <Ico icon={icon} size={20} strokeWidth={1.5} /> : icon}</span>}
      <div className="min-w-0 flex-1">
        <div className="text-body text-fg">
          {tn(title)}
          {both && <BothPcsTag />}
          {synced && <SyncedTag />}
        </div>
        {description && <div className="mt-0.5 text-caption text-fg-2">{tn(description)}</div>}
      </div>
      {children && <div className="flex shrink-0 items-center gap-2">{children}</div>}
    </Comp>
  );
}

function isIcon(x: unknown): x is Icon {
  return Array.isArray(x);
}

/** A card that expands to show nested rows (Windows 11 settings expander). */
export function Expander({
  icon,
  title,
  description,
  header,
  children,
  defaultOpen = false,
  keywords,
  both,
  synced,
}: {
  icon?: Icon;
  title: React.ReactNode;
  description?: React.ReactNode;
  header?: React.ReactNode;
  children: React.ReactNode;
  defaultOpen?: boolean;
  /** More words the settings search finds this by (the names of the rows inside). */
  keywords?: string;
  /** Works across PCs (shows the "Both PCs" tag). */
  both?: boolean;
  /** Kept the same on every connected PC (shows the "Synced" tag). */
  synced?: boolean;
}) {
  const [userOpen, setOpen] = React.useState(defaultOpen);
  const query = React.useContext(SearchContext);
  const hay = words(title, description, keywords, both ? "all pcs both" : "", synced ? "synced sync all pcs" : "");
  // Searching opens what matches inside (not the title itself).
  const open = userOpen || (!!query.trim() && !matchesSearch(query, words(title, description)) && matchesSearch(query, hay));
  if (!matchesSearch(query, hay)) return null;
  return (
    <div className="surface-card overflow-hidden">
      <div
        role="button"
        tabIndex={0}
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setOpen((o) => !o);
          }
        }}
        className="flex min-h-[68px] w-full items-center gap-4 px-4 py-3 text-left transition-colors hover:bg-card-hover"
      >
        {icon && <Ico icon={icon} size={20} strokeWidth={1.5} className="w-5" />}
        <div className="min-w-0 flex-1">
          <div className="text-body">
            {tn(title)}
            {both && <BothPcsTag />}
            {synced && <SyncedTag />}
          </div>
          {description && <div className="mt-0.5 text-caption text-fg-2">{tn(description)}</div>}
        </div>
        {header && (
          <div className="flex items-center gap-2" onClick={(e) => e.stopPropagation()}>
            {header}
          </div>
        )}
        <span className="flex h-8 w-8 items-center justify-center rounded-[var(--radius-control)] text-fg-2">
          <Ico icon={ArrowDown01Icon} size={16} className={cn("transition-transform duration-200", open && "rotate-180")} />
        </span>
      </div>
      {open && <div className="anim-fade border-t border-divider">{children}</div>}
    </div>
  );
}

/** Row inside an Expander. */
export function SubRow({ title, description, children, className }: { title: React.ReactNode; description?: React.ReactNode; children?: React.ReactNode; className?: string }) {
  return (
    <div className={cn("flex min-h-[52px] items-center gap-4 border-b border-divider py-2.5 pr-4 pl-[52px] last:border-b-0", className)}>
      <div className="min-w-0 flex-1">
        <div className="text-body">{tn(title)}</div>
        {description && <div className="mt-0.5 text-caption text-fg-2">{tn(description)}</div>}
      </div>
      {children && <div className="flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}

/** A titled group of settings that hides itself when the search leaves nothing in it. */
export function Section({ title, children }: { title: React.ReactNode; children: React.ReactNode }) {
  const query = React.useContext(SearchContext);
  // Searching for the group's name shows the whole group.
  const whole = !!query.trim() && matchesSearch(query, words(title));
  return (
    <section className="settings-section">
      <SectionTitle>{title}</SectionTitle>
      <SearchContext.Provider value={whole ? "" : query}>
        <Stack>{children}</Stack>
      </SearchContext.Provider>
    </section>
  );
}

export function SectionTitle({ children, action, className }: { children: React.ReactNode; action?: React.ReactNode; className?: string }) {
  return (
    <div className={cn("mt-7 mb-2 flex items-end justify-between gap-3", className)}>
      <h2 className="text-body-strong">{tn(children)}</h2>
      {action}
    </div>
  );
}

export function Stack({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn("flex flex-col gap-1", className)}>{children}</div>;
}

/* ───────────────────────────── Status & feedback ───────────────────────────── */

export function ProgressRing({ size = 16, className, value }: { size?: number; className?: string; value?: number }) {
  const r = (size - 3) / 2;
  const c = 2 * Math.PI * r;
  if (value !== undefined) {
    return (
      <svg width={size} height={size} className={cn("-rotate-90", className)}>
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--divider)" strokeWidth={2.5} />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke="var(--accent-text)"
          strokeWidth={2.5}
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={c * (1 - Math.max(0, Math.min(1, value)))}
          style={{ transition: "stroke-dashoffset 1s linear" }}
        />
      </svg>
    );
  }
  return (
    <svg width={size} height={size} className={className} style={{ animation: "fk-spin 0.9s linear infinite" }} role="progressbar" aria-busy="true">
      <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--accent-text)" strokeWidth={2.5} strokeLinecap="round" strokeDasharray={`${c * 0.28} ${c}`} />
    </svg>
  );
}

export type Severity = "info" | "success" | "warning" | "error";

const SEV: Record<Severity, { bg: string; dot: string; glyph: string }> = {
  info: { bg: "bg-info-bg", dot: "bg-info", glyph: "i" },
  success: { bg: "bg-success-bg", dot: "bg-success", glyph: "✓" },
  warning: { bg: "bg-caution-bg", dot: "bg-caution", glyph: "!" },
  error: { bg: "bg-danger-bg", dot: "bg-danger-fill", glyph: "✕" },
};

export function SeverityIcon({ severity, className }: { severity: Severity; className?: string }) {
  const s = SEV[severity];
  return (
    <span className={cn("inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] leading-none font-bold text-black", s.dot, severity === "error" && "text-white", className)}>
      {s.glyph}
    </span>
  );
}

export function InfoBar({
  severity = "info",
  title,
  children,
  action,
  onClose,
  className,
}: {
  severity?: Severity;
  title?: React.ReactNode;
  children?: React.ReactNode;
  action?: React.ReactNode;
  onClose?: () => void;
  className?: string;
}) {
  return (
    <div className={cn("flex min-h-12 items-start gap-3 rounded-[var(--radius-card)] border border-card-stroke px-4 py-3", SEV[severity].bg, className)}>
      <SeverityIcon severity={severity} className="mt-0.5" />
      <div className="min-w-0 flex-1 text-body">
        {title && <span className="mr-2 font-semibold">{title}</span>}
        <span className="text-fg selectable">{children}</span>
      </div>
      {action && <div className="-my-1 shrink-0">{action}</div>}
      {onClose && (
        <button onClick={onClose} aria-label="Close" className="-my-1.5 -mr-2 flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--radius-control)] text-fg-2 hover:bg-subtle-hover">
          <Ico icon={Cancel01Icon} size={14} />
        </button>
      )}
    </div>
  );
}

export function Tag({ children, tone = "neutral", className }: { children: React.ReactNode; tone?: "neutral" | "accent" | "success" | "warning" | "danger"; className?: string }) {
  const tones = {
    neutral: "bg-control text-fg-2 border-control-stroke",
    accent: "bg-accent-soft text-accent-text border-transparent",
    success: "bg-success-bg text-success border-transparent",
    warning: "bg-caution-bg text-caution border-transparent",
    danger: "bg-danger-bg text-danger border-transparent",
  };
  return <span className={cn("inline-flex h-5 items-center gap-1 rounded-full border px-2 text-caption font-medium whitespace-nowrap", tones[tone], className)}>{children}</span>;
}

/** Status dot with an optional live pulse. */
export function Dot({ tone, pulse, className }: { tone: "success" | "warning" | "danger" | "neutral" | "accent"; pulse?: boolean; className?: string }) {
  const c = { success: "bg-success", warning: "bg-caution", danger: "bg-danger", neutral: "bg-fg-4", accent: "bg-accent" }[tone];
  return (
    <span className={cn("relative inline-flex h-2 w-2 shrink-0", className)}>
      {pulse && <span className={cn("absolute inset-0 rounded-full", c)} style={{ animation: "fk-pulse 1.6s ease-out infinite" }} />}
      <span className={cn("relative inline-flex h-2 w-2 rounded-full", c)} />
    </span>
  );
}

/* ───────────────────────────── Dialog ───────────────────────────── */

export function Dialog({
  open,
  onOpenChange,
  title,
  children,
  footer,
  width = 480,
  dismissable = true,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title?: React.ReactNode;
  children: React.ReactNode;
  footer?: React.ReactNode;
  width?: number;
  dismissable?: boolean;
}) {
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal>
        <D.Overlay className="anim-fade fixed inset-0 z-40 bg-[var(--smoke)]" />
        <D.Content
          aria-describedby={undefined}
          onEscapeKeyDown={(e) => !dismissable && e.preventDefault()}
          onPointerDownOutside={(e) => e.preventDefault()}
          className="anim-dialog fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-48px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-[var(--radius-overlay)] bg-solid shadow-dialog outline-none"
          style={{ width }}
        >
          <div className="min-h-0 flex-1 overflow-y-auto p-6">
            {title ? <D.Title className="mb-3 text-subtitle">{title}</D.Title> : <D.Title className="sr-only">Dialog</D.Title>}
            {children}
          </div>
          {footer && <div className="flex shrink-0 justify-end gap-2 border-t border-divider bg-solid-2 px-6 py-5 [&>button]:min-w-[120px] [&>button]:flex-1">{footer}</div>}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}

/* ───────────────────────────── Menu flyout ───────────────────────────── */

export function Menu({ trigger, children, align = "end" }: { trigger: React.ReactNode; children: React.ReactNode; align?: "start" | "end" }) {
  return (
    <M.Root modal={false}>
      <M.Trigger asChild>{trigger}</M.Trigger>
      <M.Portal>
        <M.Content align={align} sideOffset={4} className="anim-flyout z-50 min-w-[180px] rounded-[var(--radius-overlay)] bg-flyout p-1 shadow-flyout">
          {children}
        </M.Content>
      </M.Portal>
    </M.Root>
  );
}

export function MenuItem({ icon, children, onSelect, danger }: { icon?: Icon; children: React.ReactNode; onSelect: () => void; danger?: boolean }) {
  return (
    <M.Item
      onSelect={onSelect}
      className={cn("flex h-8 items-center gap-3 rounded-[var(--radius-control)] px-3 text-body outline-none data-[highlighted]:bg-subtle-hover", danger && "text-danger")}
    >
      {icon && <Ico icon={icon} size={16} />}
      {children}
    </M.Item>
  );
}

export const MenuSeparator = () => <M.Separator className="my-1 h-px bg-divider" />;

/* ───────────────────────────── Pairing code input ───────────────────────────── */

const CODE_LEN = 8;

function cleanCode(v: string) {
  return v
    .toUpperCase()
    .replace(/[^A-Z0-9]/g, "")
    .slice(0, CODE_LEN);
}

/**
 * Eight boxes (ABCD-1234). One real input underneath, so fast typing, paste, Backspace and
 * IME all behave natively; the boxes only draw its value.
 */
export function CodeInput({ value, onChange, onComplete, disabled, autoFocus, error }: { value: string; onChange: (v: string) => void; onComplete?: (v: string) => void; disabled?: boolean; autoFocus?: boolean; error?: boolean }) {
  const ref = React.useRef<HTMLInputElement>(null);
  const [focused, setFocused] = React.useState(false);
  React.useEffect(() => {
    if (autoFocus) ref.current?.focus();
  }, [autoFocus]);
  return (
    <div className="relative mx-auto w-fit" onClick={() => ref.current?.focus()}>
      <input
        ref={ref}
        value={value}
        disabled={disabled}
        autoComplete="one-time-code"
        spellCheck={false}
        aria-label="Pairing code"
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onChange={(e) => {
          const v = cleanCode(e.target.value);
          onChange(v);
          if (v.length === CODE_LEN && v !== value) onComplete?.(v);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && value.length === CODE_LEN) onComplete?.(value);
        }}
        className="absolute inset-0 z-10 h-full w-full cursor-default opacity-0 focus-visible:outline-none"
      />
      <div className="flex items-center justify-center gap-1.5" aria-hidden>
        {Array.from({ length: CODE_LEN }, (_, i) => {
          const caret = focused && i === Math.min(value.length, CODE_LEN - 1);
          return (
            <React.Fragment key={i}>
              {i === 4 && <span className="w-2 text-center text-subtitle text-fg-3">–</span>}
              <span
                className={cn(
                  "flex h-12 w-10 items-center justify-center rounded-[var(--radius-control)] border border-control-stroke bg-control font-mono text-[22px] font-semibold",
                  "shadow-[inset_0_-1px_0_var(--input-line)] transition-colors",
                  caret && "bg-solid shadow-[inset_0_-2px_0_var(--accent-text)]",
                  error && !value && "shadow-[inset_0_-2px_0_var(--danger)]",
                  disabled && "opacity-60",
                )}
              >
                {value[i] ?? (caret ? <span className="h-6 w-px animate-pulse bg-fg" /> : "")}
              </span>
            </React.Fragment>
          );
        })}
      </div>
    </div>
  );
}

/** Code shown in large tiles on the sharing PC. */
export function CodeDisplay({ code }: { code: string }) {
  const chars = code.replace(/[^A-Z0-9]/gi, "").toUpperCase().split("");
  return (
    <div className="flex items-center justify-center gap-1.5 selectable" aria-label={`Code ${code}`}>
      {chars.map((c, i) => (
        <React.Fragment key={i}>
          {i === 4 && <span className="w-2 text-center text-subtitle text-fg-3">–</span>}
          <span className="flex h-14 w-11 items-center justify-center rounded-[var(--radius-control)] border border-control-stroke bg-control font-mono text-[28px] font-semibold">{c}</span>
        </React.Fragment>
      ))}
    </div>
  );
}
