import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AppWindow,
  Monitor,
  Blocks,
  Globe,
  Gamepad2,
  MessagesSquare,
  Chrome,
} from "lucide-react";
import type { Integration } from "../model";
import css from "../settings.module.css";
const icons = new Map<string, Promise<string | null>>();
function load(path: string) {
  const cached = icons.get(path);
  if (cached) return cached;
  const request = invoke<string | null>("app_icon", { path }).catch(() => null);
  if (icons.size >= 512) icons.delete(icons.keys().next().value!);
  icons.set(path, request);
  return request;
}
export function AppIcon({
  app,
  path = app?.executable,
}: {
  app?: Integration;
  path?: string | null;
}) {
  const [icon, set] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    set(null);
    if (path)
      void load(path).then((src) => {
        if (active) set(src);
      });
    return () => {
      active = false;
    };
  }, [path]);
  const Icon =
    app?.id === "chrome"
      ? Chrome
      : app?.id === "steam"
        ? Gamepad2
        : app?.id === "discord"
          ? MessagesSquare
          : app?.kind === "desktop"
            ? Monitor
            : app?.kind === "lua"
              ? Blocks
              : app?.kind === "browser" || app?.kind === "website"
                ? Globe
                : AppWindow;
  return (
    <span aria-hidden="true" className={css.appIcon}>
      {icon ? <img src={icon} alt="" /> : <Icon />}
    </span>
  );
}
