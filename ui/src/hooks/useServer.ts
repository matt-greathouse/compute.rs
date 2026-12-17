import { useState, useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { act, type ServiceStatus } from "../lib/commands";
export function useServer() {
  const [status, setStatus] = useState<ServiceStatus>("checking");
  const [revision, bump] = useState(0);
  const [restart, markRestart] = useState(false);
  useEffect(() => {
    let active = true,
      received = false;
    const events = listen<ServiceStatus>("server-status", ({ payload }) => {
      if (!active) return;
      received = true;
      bump((v) => v + 1);
      setStatus(payload);
      if (payload === "stopped" || payload === "running") markRestart(false);
    });
    void events
      .then(() => act("status"))
      .then((v) => {
        if (active && !received) setStatus(v.status);
      })
      .catch(() => {
        if (active) setStatus("failed");
      });
    return () => {
      active = false;
      void events.then((off) => off());
    };
  }, []);
  return {
    revision,
    status,
    running: status === "running",
    restart,
    markRestart,
  };
}
