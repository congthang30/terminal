export function showCloseConfirmationDialog(
  parent: HTMLElement,
  busyCount: number,
): Promise<boolean> {
  return new Promise((resolve) => {
    const backdrop = document.createElement("div");
    backdrop.className = "modal-backdrop";

    const dialog = document.createElement("div");
    dialog.className = "modal-card";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");

    const title = document.createElement("h2");
    title.className = "modal-title";
    title.textContent = "Active processes running";

    const body = document.createElement("p");
    body.className = "modal-body";
    const noun = busyCount === 1 ? "pane has" : "panes have";
    body.textContent = `${busyCount} ${noun} an active foreground process. Close ct-terminal and terminate them?`;

    const actions = document.createElement("div");
    actions.className = "modal-actions";

    const cancelButton = document.createElement("button");
    cancelButton.type = "button";
    cancelButton.className = "modal-btn";
    cancelButton.textContent = "Cancel";

    const confirmButton = document.createElement("button");
    confirmButton.type = "button";
    confirmButton.className = "modal-btn modal-btn-danger";
    confirmButton.textContent = "Close anyway";

    const cleanup = (confirmed: boolean): void => {
      document.removeEventListener("keydown", onKeyDown);
      backdrop.remove();
      resolve(confirmed);
    };

    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === "Escape") {
        event.preventDefault();
        cleanup(false);
      }
    };

    cancelButton.addEventListener("click", () => cleanup(false));
    confirmButton.addEventListener("click", () => cleanup(true));
    document.addEventListener("keydown", onKeyDown);

    actions.append(cancelButton, confirmButton);
    dialog.append(title, body, actions);
    backdrop.appendChild(dialog);
    parent.appendChild(backdrop);
    cancelButton.focus();
  });
}
