import type { View } from "../hooks/useSettingsView";
import { ArrowUpRight, Plus, Trash2 } from "lucide-react";
import { Panel, Row, Select } from "../components/Controls";
import css from "../settings.module.css";

export function Models({ view }: { view: View }) {
  const {
    s,
    problem,
    connectionStatus,
    selected,
    pick,
    choose,
    profile,
    change,
    navigate,
    model,
    test,
    add,
    remove,
  } = view;
  return (
    <>
      <Panel label="Model profile">
        <Row
          title="Editing"
          hint={
            s.active === selected
              ? "Active profile"
              : "Separate settings for a workflow"
          }
        >
          <Select
            label="Model profile"
            options={Object.keys(s.profiles)}
            value={selected}
            onChange={pick}
          />
          <button onClick={() => add("profile")}>
            <Plus />
            New
          </button>
        </Row>
        <Row title="Provider">
          <Select
            label="Model provider"
            value={profile.provider}
            options={Object.keys(s.providers)}
            onChange={(provider) => model({ provider })}
          />
          <button
            aria-label="Configure provider"
            onClick={() => {
              choose(profile.provider);
              navigate("Providers");
            }}
          >
            <ArrowUpRight />
          </button>
        </Row>
        <Row title="Model ID">
          <input
            aria-label="Model ID"
            value={profile.model}
            onChange={(e) => model({ model: e.target.value })}
          />
        </Row>
        <Row
          title="Connection"
          hint={
            <span role="status">
              {connectionStatus[selected] ??
                "Sends a short test message to the selected provider."}
            </span>
          }
        >
          <button onClick={() => test(selected)} disabled={!!problem}>
            Test profile
          </button>
        </Row>
      </Panel>
      <Panel label="Generation">
        <Row title="Temperature" hint="Lower values favor consistency.">
          <input
            aria-label="Temperature"
            type="range"
            min="0"
            max="2"
            step=".05"
            value={profile.temperature}
            onChange={(e) => model({ temperature: +e.target.value })}
          />
          <output>{profile.temperature.toFixed(2)}</output>
        </Row>
        <Row title="Timeout" hint="Seconds to wait for a response">
          <input
            aria-label="Timeout"
            type="number"
            min="1"
            max="3600"
            value={profile.timeout}
            onChange={(e) => model({ timeout: +e.target.value })}
          />
        </Row>
        <Row
          title="Maximum output tokens"
          hint="Leave blank for the provider default."
        >
          <input
            aria-label="Maximum output tokens"
            type="number"
            min="1"
            value={String(profile.parameters.max_tokens ?? "")}
            onChange={(e) => {
              const parameters = { ...profile.parameters };
              if (e.target.value)
                parameters.max_tokens = Number(e.target.value);
              else delete parameters.max_tokens;
              model({ parameters });
            }}
          />
        </Row>
      </Panel>
      {selected !== s.active && (
        <div className={css.actions}>
          <button onClick={() => remove("profiles", selected)}>
            <Trash2 />
            Remove
          </button>
          <button onClick={() => change({ active: selected })}>
            Set as active
          </button>
        </div>
      )}
    </>
  );
}
