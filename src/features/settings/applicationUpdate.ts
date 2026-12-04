import { Update } from "@tauri-apps/plugin-updater";
import { invoke } from "../../tauri";

export async function checkApplicationUpdate(): Promise<Update | null> {
  const metadata = await invoke<ConstructorParameters<typeof Update>[0] | null>("check_application_update");
  if (!metadata) return null;
  const notes = metadata.rawJson.notes;
  return new Update({
    ...metadata,
    body: metadata.body ?? (typeof notes === "string" ? notes : undefined),
  });
}
