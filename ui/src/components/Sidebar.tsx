import type { View } from "../hooks/useSettingsView";
import {
  Settings2,
  LayoutGrid,
  Boxes,
  Plug,
  Globe,
  Network,
  Video,
  ShieldCheck,
  SlidersHorizontal,
  Search,
  ChevronRight,
  X,
} from "lucide-react";
import css from "../settings.module.css";
import mark from "../../mark.svg";
const icons = {
  General: Settings2,
  Apps: LayoutGrid,
  Models: Boxes,
  Providers: Plug,
  Browsers: Globe,
  Server: Network,
  Recording: Video,
  Permissions: ShieldCheck,
  Advanced: SlidersHorizontal,
};

export function Sidebar({ view }: { view: View }) {
  const {
    info,
    s,
    saved,
    status,
    tab,
    q,
    pick,
    finder,
    navigate,
    search,
    results,
  } = view;
  return (
    <aside>
      <div className={css.brand}>
        <img src={mark} alt="" />
        Compute
      </div>
      <div className={css.find}>
        <Search size={15} />
        <input
          ref={finder}
          aria-label="Search settings"
          placeholder="Search settings"
          value={q}
          onChange={(e) => search(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && results[0])
              navigate(results[0].section, results[0].label);
            if (e.key === "Escape") search("");
          }}
        />
        {q ? (
          <button aria-label="Clear search" onClick={() => search("")}>
            <X />
          </button>
        ) : (
          <kbd>{info.platform === "macos" ? "⌘" : "Ctrl "}K</kbd>
        )}
      </div>
      <nav>
        {results.map(({ section: title, label }) => {
          const Icon = icons[title];
          return (
            <button
              key={title + label}
              aria-current={title === tab ? "page" : undefined}
              onClick={() => navigate(title, label)}
            >
              <Icon />
              {label ? (
                <span className={css.match}>
                  {label}
                  <small>{title}</small>
                </span>
              ) : (
                title
              )}
            </button>
          );
        })}
        {!results.length && <p>No matching settings</p>}
      </nav>
      <button
        className={css.health}
        onClick={() => navigate("Server")}
        data-status={status}
      >
        <i />
        Server {status}
      </button>
      <div className={css.identity}>
        <span>{saved.active.charAt(0).toUpperCase()}</span>
        <div>
          <small>Active profile</small>
          <strong>{saved.active}</strong>
        </div>
        <button
          aria-label="View active profile"
          onClick={() => {
            pick(saved.active in s.profiles ? saved.active : s.active);
            navigate("Models");
          }}
        >
          <ChevronRight />
        </button>
      </div>
    </aside>
  );
}
