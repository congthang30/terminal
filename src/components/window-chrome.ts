import { getCurrentWindow } from "@tauri-apps/api/window";

type ResizeDirection =
  "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";

const RESIZE_DIRECTIONS: readonly ResizeDirection[] = [
  "North",
  "South",
  "East",
  "West",
  "NorthWest",
  "NorthEast",
  "SouthWest",
  "SouthEast",
];

const INTERACTIVE_SELECTOR = "button, input, select, textarea, a, [data-no-drag='true']";

export function mountWindowChrome(frameElement: HTMLElement, dragElement: HTMLElement): void {
  for (const direction of RESIZE_DIRECTIONS) {
    const handle = document.createElement("div");
    handle.className = "resize-handle";
    handle.dataset.direction = direction;
    handle.addEventListener("mousedown", (event) => {
      if (event.button !== 0) {
        return;
      }
      event.preventDefault();
      void startWindowResize(direction);
    });
    frameElement.appendChild(handle);
  }

  dragElement.addEventListener("mousedown", (event) => {
    if (event.button !== 0 || isInteractiveTarget(event.target)) {
      return;
    }
    if (event.detail === 2) {
      void toggleWindowMaximize();
      return;
    }
    void startWindowDrag();
  });
}

function isInteractiveTarget(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(INTERACTIVE_SELECTOR) !== null;
}

async function startWindowDrag(): Promise<void> {
  try {
    await getCurrentWindow().startDragging();
  } catch (error) {
    reportChromeError("startDragging", error);
  }
}

async function startWindowResize(direction: ResizeDirection): Promise<void> {
  try {
    await getCurrentWindow().startResizeDragging(direction);
  } catch (error) {
    reportChromeError("startResizeDragging", error);
  }
}

async function toggleWindowMaximize(): Promise<void> {
  try {
    await getCurrentWindow().toggleMaximize();
  } catch (error) {
    reportChromeError("toggleMaximize", error);
  }
}

export async function closeApplicationWindow(): Promise<void> {
  try {
    await getCurrentWindow().close();
  } catch (error) {
    reportChromeError("close", error);
  }
}

export async function destroyApplicationWindow(): Promise<void> {
  try {
    await getCurrentWindow().destroy();
  } catch (error) {
    reportChromeError("destroy", error);
  }
}

export function onWindowCloseRequested(handler: () => Promise<boolean>): void {
  void getCurrentWindow().onCloseRequested(async (event) => {
    event.preventDefault();
    const shouldClose = await handler();
    if (shouldClose) {
      await destroyApplicationWindow();
    }
  });
}

function reportChromeError(action: string, error: unknown): void {
  const message = error instanceof Error ? error.message : String(error);
  document.dispatchEvent(new CustomEvent("ct:chrome-error", { detail: { action, message } }));
}
