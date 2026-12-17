import { useState, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { SettingsApp } from "./App";
import { act } from "./lib/commands";
import type { Info } from "./model";
import "./styles/tokens.css";
import css from "./settings.module.css";
function Root() {
  const [info, set] = useState<Info>(),
    [error, warn] = useState("");
  useEffect(() => {
    void invoke<Info>("settings")
      .then(set)
      .catch((e) => warn(String(e)));
  }, []);
  if (error)
    return (
      <article>
        <h1>Unable to load settings</h1>
        <p>{error}</p>
        <button onClick={() => window.location.reload()}>Try again</button>
        <button onClick={() => act("config")}>Show folder</button>
      </article>
    );
  return info ? (
    <SettingsApp info={info} />
  ) : (
    <div className={css.loading}>Opening compute.rs…</div>
  );
}
createRoot(document.getElementById("root")!).render(<Root />);
