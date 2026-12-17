import type { View } from "../hooks/useSettingsView";
import {
  Settings2,
  LayoutGrid,
  Plug,
  ShieldCheck,
  ChevronRight,
} from "lucide-react";
import { sections } from "../model";
import css from "../settings.module.css";
import mark from "../../mark.svg";
const icons = {
  General: Settings2,
  Apps: LayoutGrid,
  Permissions: ShieldCheck,
  Connections: Plug,
};
export function Sidebar({ view }: { view: View }) {
  const { tab, status, navigate } = view;
  return (
    <aside>
      <div className={css.brand}>
        <img src={mark} alt="" />
        compute.rs
      </div>
      <nav aria-label="Settings">
        {sections.map((title) => {
          const Icon = icons[title];
          return (
            <button
              key={title}
              aria-current={title === tab ? "page" : undefined}
              onClick={() => navigate(title)}
            >
              <Icon />
              {title}
            </button>
          );
        })}
      </nav>
      <button
        className={css.health}
        onClick={() => navigate("Connections")}
        data-status={status}
      >
        <i />
        Server {status}
        <ChevronRight />
      </button>
    </aside>
  );
}
