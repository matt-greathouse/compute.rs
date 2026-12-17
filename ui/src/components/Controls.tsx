import type { ReactNode } from "react";
import * as Switch from "@radix-ui/react-switch";
import css from "../settings.module.css";
export function Row({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={css.row} data-setting={title}>
      <div>
        <strong>{title}</strong>
        {hint && <p>{hint}</p>}
      </div>
      <div className={css.control}>{children}</div>
    </div>
  );
}
export function Panel({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <section>
      <h2>{label}</h2>
      <div className={css.panel}>{children}</div>
    </section>
  );
}
export function Toggle({
  label,
  value,
  onChange,
}: {
  label: string;
  value: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <Switch.Root
      aria-label={label}
      className={css.toggle}
      checked={value}
      onCheckedChange={onChange}
    >
      <Switch.Thumb />
    </Switch.Root>
  );
}
export function Select({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: string[];
  onChange: (v: string) => void;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      {options.map((k) => (
        <option key={k}>{k}</option>
      ))}
    </select>
  );
}
