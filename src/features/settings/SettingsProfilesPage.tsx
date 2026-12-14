import { AlertDialog, Dialog } from "../../components/common/MashDialog";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Pencil1Icon, TrashIcon } from "@radix-ui/react-icons";
import { Box, Button, Flex, Heading, IconButton, Text, TextField } from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { MashSelect } from "../../components/common/MashSelect";
import { AddRowTrigger } from "../../components/common/AddRowTrigger";
import { invoke, listen } from "../../tauri";
import type { Profile } from "../../types/profile";
import { SERVERS, SERVER_LABELS, type Server } from "../../types/server";

type Draft = { kind: "create"; name: string; server: Server }
  | { kind: "rename"; id: string; name: string }
  | { kind: "delete"; profile: Profile; confirmation: string };

export function SettingsProfilesPage({ server }: { server?: Server | null }) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [currentServer, setCurrentServer] = useState<Server>("JP");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const profilesRequest = useRef(0);

  const refreshProfiles = useCallback(async () => {
    const request = ++profilesRequest.current;
    const entries = (await invoke<Profile[]>("list_profiles")) ?? [];
    if (request !== profilesRequest.current) return;
    setProfiles(entries);
    setDraft((current) => {
      if (current?.kind !== "delete") return current;
      const profile = entries.find(({ id }) => id === current.profile.id);
      if (!profile) return null;
      if (profile.name === current.profile.name) return current;
      return { kind: "delete", profile, confirmation: "" };
    });
  }, []);

  useEffect(() => {
    let alive = true;
    const reload = () => {
      if (!alive) return;
      void refreshProfiles().catch((reason: unknown) => {
        if (alive) setError(String(reason));
      });
    };
    const subscription = listen("profiles-changed", reload);
    void subscription.then(reload, (reason: unknown) => {
      console.error(reason);
      reload();
    });
    return () => {
      alive = false;
      profilesRequest.current += 1;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [refreshProfiles]);

  useEffect(() => {
    if (server) return;
    let active = true;
    void invoke<Profile>("current_profile").then((profile) => {
      if (active && profile) setCurrentServer(profile.server);
    }).catch(console.error);
    return () => { active = false; };
  }, [server]);

  const edit = (next: Draft | null) => {
    setDraft(next);
    setError(null);
  };

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving || !draft) return;
    setSaving(true);
    setError(null);

    try {
      switch (draft.kind) {
        case "rename":
          await invoke<Profile>("rename_profile", { id: draft.id, name: draft.name });
          break;
        case "delete":
          await invoke("delete_profile", { id: draft.profile.id, confirmation: draft.confirmation })
            .catch(async (reason: unknown) => {
              await refreshProfiles().catch(console.error);
              throw reason;
            });
          break;
        case "create": {
          const created = await invoke<Profile>("create_profile", { name: draft.name, server: draft.server });
          setDraft(null);
          await invoke("open_profile", { id: created.id }).catch((reason: unknown) => {
            setError(`已创建「${created.name}」，打开窗口失败。 ${String(reason)}`);
          });
          break;
        }
      }
      setDraft(null);
      await refreshProfiles();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  const nameField = draft && draft.kind !== "delete" && (
    <TextField.Root
      autoFocus
      aria-label="账号配置名称"
      placeholder="账号配置名称"
      value={draft.name}
      disabled={saving}
      onChange={(event) => setDraft({ ...draft, name: event.target.value })}
    />
  );
  const feedback = error && <Text as="p" size="2" role="alert" color="red">{error}</Text>;

  return (
    <Flex direction="column" gap="3" py="4" className="settings-basic">
      <Heading as="h2" size="3">账号配置</Heading>
      <Flex asChild direction="column" gap="2" m="0" p="0">
        <ul role="list" className="settings-profile-list">
          {profiles.map((profile) => (
            <li key={profile.id}>
              {draft?.kind === "rename" && draft.id === profile.id ? (
                <Flex asChild align="center" gap="3" minHeight="32px">
                  <form onSubmit={submit}>
                    <Box flexGrow="1" minWidth="0">{nameField}</Box>
                    <Flex gap="3" flexShrink="0">
                      <SettingsResourceAction type="submit" disabled={saving}>保存</SettingsResourceAction>
                      <SettingsResourceAction disabled={saving} onClick={() => edit(null)}>取消</SettingsResourceAction>
                    </Flex>
                  </form>
                </Flex>
              ) : (
                <Flex align="center" justify="between" gap="3" minHeight="32px">
                  <Text size="2" weight="medium" truncate title={profile.name}>{profile.name}</Text>
                  <Flex gap="3" flexShrink="0">
                    <IconButton
                      type="button"
                      size="1"
                      variant="ghost"
                      title="编辑"
                      aria-label={`编辑 ${profile.name}`}
                      disabled={saving}
                      onClick={() => edit({ kind: "rename", id: profile.id, name: profile.name })}
                    >
                      <Pencil1Icon aria-hidden />
                    </IconButton>
                    <IconButton
                      type="button"
                      size="1"
                      variant="ghost"
                      color="red"
                      title="删除"
                      aria-label={`删除 ${profile.name}`}
                      disabled={saving}
                      onClick={() => edit({ kind: "delete", profile, confirmation: "" })}
                    >
                      <TrashIcon aria-hidden />
                    </IconButton>
                  </Flex>
                </Flex>
              )}
            </li>
          ))}
        </ul>
      </Flex>
      <Dialog.Root
        open={draft?.kind === "create"}
        onOpenChange={(open) => {
          if (open) edit({ kind: "create", name: "", server: server ?? currentServer });
          else if (!saving) edit(null);
        }}
      >
        <Dialog.Trigger>
          <AddRowTrigger className="settings-profile-add" iconSize={16} transparentIconBackground disabled={saving}>
            新建账号配置
          </AddRowTrigger>
        </Dialog.Trigger>
        {draft?.kind === "create" && (
          <Dialog.Content maxWidth="420px" aria-describedby={undefined}>
            <Dialog.Title>新建账号配置</Dialog.Title>
            <form onSubmit={submit}>
              <Flex direction="column" gap="3">
                {nameField}
                <MashSelect label="区服" value={draft.server} disabled={saving} onValueChange={(server: Server) => setDraft({ ...draft, server })}>
                  {SERVERS.map((server) => (
                    <MashSelect.Item key={server} value={server}>{SERVER_LABELS[server]}</MashSelect.Item>
                  ))}
                </MashSelect>
                {feedback}
                <Dialog.Actions>
                  <Dialog.Close>
                    <Button type="button" variant="soft" color="gray" disabled={saving}>取消</Button>
                  </Dialog.Close>
                  <Button type="submit" disabled={saving}>创建并打开</Button>
                </Dialog.Actions>
              </Flex>
            </form>
          </Dialog.Content>
        )}
      </Dialog.Root>
      <AlertDialog.Root open={draft?.kind === "delete"} onOpenChange={(open) => { if (!open && !saving) edit(null); }}>
        {draft?.kind === "delete" && (
          <AlertDialog.Content maxWidth="420px">
            <AlertDialog.Title>删除账号配置</AlertDialog.Title>
            <AlertDialog.Description size="2" mb="2">
              请输入「{draft.profile.name}」确认删除。删除后会保留本地数据。
            </AlertDialog.Description>
            <form onSubmit={submit}>
              <Flex direction="column" gap="3">
                <TextField.Root
                  aria-label="确认配置名称"
                  placeholder="输入账号配置名称"
                  value={draft.confirmation}
                  disabled={saving}
                  onChange={(event) => setDraft({ ...draft, confirmation: event.target.value })}
                />
                {feedback}
                <AlertDialog.Actions>
                  <AlertDialog.Cancel>
                    <Button type="button" variant="soft" color="gray" disabled={saving}>取消</Button>
                  </AlertDialog.Cancel>
                  <Button type="submit" color="red" disabled={saving || draft.confirmation !== draft.profile.name}>
                    确认删除
                  </Button>
                </AlertDialog.Actions>
              </Flex>
            </form>
          </AlertDialog.Content>
        )}
      </AlertDialog.Root>
      {(!draft || draft.kind === "rename") && error && <FooterNote role="alert">{error}</FooterNote>}
    </Flex>
  );
}
