import { useState, useEffect } from "react";
import { act } from "../lib/commands";
export function usePermissions(
  visible: boolean,
  warn: (message: string) => void,
  refresh: number,
) {
  const [access, setAccess] = useState<Awaited<ReturnType<typeof act>>>();
  useEffect(() => {
    let active = true;
    if (visible)
      void act("permissions")
        .then((v) => {
          if (active) setAccess(v);
        })
        .catch((e) => {
          if (active) warn(String(e));
        });
    return () => {
      active = false;
    };
  }, [visible, warn, refresh]);
  return { access, setAccess };
}
