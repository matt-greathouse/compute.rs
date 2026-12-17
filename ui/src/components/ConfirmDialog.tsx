import type { View } from "../hooks/useSettingsView";
import css from "../settings.module.css";
import * as Dialog from "@radix-ui/react-dialog";
export function ConfirmDialog({ view }: { view: View }) {
  const { modal, newName, name, invalidName, ask } = view;
  return (
    <Dialog.Root
      open={!!modal}
      onOpenChange={(o) => {
        if (!o) ask(null);
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className={css.overlay} />
        <Dialog.Content className={css.modal}>
          <Dialog.Title>{modal?.title}</Dialog.Title>
          <Dialog.Description>{modal?.hint}</Dialog.Description>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (!invalidName) {
                ask(null);
                modal?.run(newName);
              }
            }}
          >
            {modal?.name && (
              <>
                <input
                  aria-label="Name"
                  placeholder="Name"
                  value={newName}
                  onChange={(e) => name(e.target.value)}
                />
                {invalidName && newName && (
                  <p className={css.error}>Choose a valid, unique name.</p>
                )}
              </>
            )}
            <div className={css.actions}>
              <Dialog.Close asChild>
                <button type="button">Cancel</button>
              </Dialog.Close>
              <button
                className={modal?.danger ? css.danger : css.primary}
                disabled={!!invalidName}
              >
                {modal?.label}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
