import type { View } from "../hooks/useSettingsView";
import { Plus, Trash2 } from "lucide-react";
import { Panel, Row, Toggle, Select } from "../components/Controls";

export function Providers({ view }: { view: View }) {
  const {
    s,
    problem,
    provider,
    choose,
    connection,
    navigate,
    updateProvider,
    secret,
    test,
    add,
    remove,
    linked,
  } = view;
  return (
    <>
      <Panel label="Connection">
        <Row title="Provider">
          <Select
            label="Provider"
            value={provider}
            options={Object.keys(s.providers)}
            onChange={choose}
          />
          <button onClick={() => add("provider")}>
            <Plus />
            New
          </button>
        </Row>
        <Row title="API base URL" hint="OpenAI-compatible endpoint">
          <input
            aria-label="API base URL"
            placeholder="https://…/v1"
            value={connection.endpoint}
            onChange={(e) => updateProvider({ endpoint: e.target.value })}
          />
        </Row>
        <Row title="Use an API key">
          <Toggle
            label="Use an API key"
            value={connection.authenticated}
            onChange={(authenticated) => updateProvider({ authenticated })}
          />
        </Row>
        {connection.authenticated && (
          <Row
            title="API key"
            hint="Saved in the system credential store. Leave blank to keep the current key."
          >
            {secret("key-" + provider)}
          </Row>
        )}
      </Panel>
      <Panel label="Linked profiles">
        {linked.map((k) => (
          <Row key={k} title={k} hint={s.profiles[k].model}>
            <button disabled={!!problem} onClick={() => test(k)}>
              Test profile
            </button>
          </Row>
        ))}
        {!linked.length && (
          <Row
            title="No profiles yet"
            hint="Add a profile to test this provider."
          >
            <button
              onClick={() => {
                navigate("Models");
                add("profile");
              }}
            >
              Add profile
            </button>
          </Row>
        )}
      </Panel>
      <button
        disabled={!!linked.length}
        title={linked.length ? "Reassign linked profiles first" : ""}
        onClick={() => remove("providers", provider)}
      >
        <Trash2 />
        Remove provider
      </button>
    </>
  );
}
