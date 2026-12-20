export function handleInvalidShortcut(event, saveLabel) {
  if (event.key.toLowerCase() !== "x" || event.ctrlKey || event.metaKey || event.altKey || event.isComposing) {
    return false;
  }
  event.preventDefault();
  if (!event.repeat) saveLabel("invalid");
  return true;
}
