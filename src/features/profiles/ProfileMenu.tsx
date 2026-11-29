import { useEffect, useState, type FormEvent } from "react";
import { Button, Dialog, Flex, Select, Text, TextField } from "@radix-ui/themes";
import { PersonIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import type { Profile } from "../../types/profile";
import { SERVER_LABELS, type Server } from "../../types/server";

type Draft = { kind: "create"; name: string; server: Server }
  | { kind: "rename"; id: string; name: string };

export function ProfileMenu({ server }: { server: Server }) {
  const [current, setCurrent] = useState<Profile | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    let receivedEvent = false;
    const subscription = listen<Profile>("profile-changed", ({ payload }) => {
      receivedEvent = true;
      if (alive) setCurrent(payload);
    });
    void invoke<Profile>("current_profile").then((profile) => {
      if (alive && !receivedEvent && profile) setCurrent(profile);
    }).catch((reason: unknown) => { if (alive) setError(String(reason)); });
    return () => {
      alive = false;
      void subscription.then((unlisten) => unlisten()).catch(console.error);
    };
  }, []);

  const refresh = async () => {
    setProfiles(await invoke<Profile[]>("list_profiles"));
  };

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const changeOpen = (next: boolean) => {
    setOpen(next);
    setDraft(null);
    setError(null);
    if (next) void run(refresh);
  };

  const openWindow = async (id: string) => {
    await invoke("open_profile", { id });
    changeOpen(false);
  };

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy || !draft) return;
    void run(async () => {
      if (draft.kind === "rename") {
        const renamed = await invoke<Profile>("rename_profile", { id: draft.id, name: draft.name });
        if (renamed.id === current?.id) setCurrent(renamed);
        setDraft(null);
        await refresh();
      } else {
        const created = await invoke<Profile>("create_profile", { name: draft.name, server: draft.server });
        setDraft(null);
        try {
          await openWindow(created.id);
        } catch (reason) {
          await refresh().catch(console.error);
          throw reason;
        }
      }
    });
  };

  return (
    <Dialog.Root open={open} onOpenChange={changeOpen}>
      <Dialog.Trigger>
        <Button size="1" color="gray" aria-label="管理账号配置" title={current?.name}>
          <PersonIcon />
          <Text size="1" truncate style={{ maxWidth: "9em" }}>{current?.name ?? "账号配置"}</Text>
        </Button>
      </Dialog.Trigger>
      <Dialog.Content maxWidth="460px">
        <Dialog.Title>账号配置</Dialog.Title>
        <Dialog.Description size="2" mb="4">管理并打开各账号的窗口。</Dialog.Description>
        <Flex direction="column" gap="2">
          {profiles.map((profile) => (
            <Flex key={profile.id} gap="2" align="center" justify="between">
              <Text size="2" truncate title={profile.name}>{profile.name} · {SERVER_LABELS[profile.server]}</Text>
              <Flex gap="2" flexShrink="0">
                <Button size="1" variant="soft" color="gray" disabled={busy} onClick={() => {
                  setDraft({ kind: "rename", id: profile.id, name: profile.name });
                  setError(null);
                }} aria-label={`重命名 ${profile.name}`}>重命名</Button>
                {profile.id === current?.id ? <Text size="1" color="gray">当前窗口</Text> : (
                  <Button size="1" variant="soft" disabled={busy} onClick={() => void run(() => openWindow(profile.id))} aria-label={`打开 ${profile.name}`}>打开</Button>
                )}
              </Flex>
            </Flex>
          ))}
        </Flex>
        {draft && (
          <form onSubmit={submit}>
            <Flex mt="4" gap="2" wrap="wrap" align="center">
              <TextField.Root autoFocus aria-label="账号配置名称" placeholder="账号配置名称" value={draft.name}
                onChange={(event) => setDraft({ ...draft, name: event.target.value })} />
              {draft.kind === "create" && (
                <Select.Root value={draft.server} onValueChange={(value: Server) => setDraft({ ...draft, server: value })}>
                  <Select.Trigger aria-label="区服" />
                  <Select.Content>
                    <Select.Item value="CN">国服</Select.Item>
                    <Select.Item value="JP">日服</Select.Item>
                  </Select.Content>
                </Select.Root>
              )}
              <Button type="submit" disabled={busy}>{draft.kind === "create" ? "创建并打开" : "保存名称"}</Button>
              <Button type="button" variant="ghost" color="gray" onClick={() => setDraft(null)} disabled={busy}>取消</Button>
            </Flex>
          </form>
        )}
        {error && <Text as="p" size="2" role="alert" color="red" mt="3">{error}</Text>}
        <Flex mt="4" justify="end" gap="2">
          {draft?.kind !== "create" && <Button size="2" variant="soft" disabled={busy} onClick={() => setDraft({ kind: "create", name: "", server })}>新建账号配置</Button>}
          <Dialog.Close><Button size="2" color="gray" variant="soft">关闭</Button></Dialog.Close>
        </Flex>
      </Dialog.Content>
    </Dialog.Root>
  );
}
