import { useEffect, useState } from "react";
import { Button, Flex, Popover, Separator, Text } from "@radix-ui/themes";
import { CheckIcon, ChevronRightIcon, GearIcon, PersonIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import type { Profile } from "../../types/profile";

interface ProfileMenuProps {
  onOpenSettings?: () => void;
  settingsDisabled?: boolean;
}

export function ProfileMenu({ onOpenSettings, settingsDisabled }: ProfileMenuProps) {
  const [current, setCurrent] = useState<Profile | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [open, setOpen] = useState(false);
  const [opening, setOpening] = useState(false);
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

  useEffect(() => {
    if (!open) return;
    let alive = true;
    void invoke<Profile[]>("list_profiles").then((entries) => {
      if (alive) setProfiles(entries ?? []);
    }).catch((reason: unknown) => { if (alive) setError(String(reason)); });
    return () => { alive = false; };
  }, [open]);

  const changeOpen = (next: boolean) => {
    setOpen(next);
    setError(null);
    if (!next) setProfiles([]);
  };

  const selectProfile = async (id: string) => {
    if (id === current?.id) {
      changeOpen(false);
      return;
    }

    setOpening(true);
    setError(null);
    try {
      await invoke("open_profile", { id });
      changeOpen(false);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setOpening(false);
    }
  };

  return (
    <Popover.Root open={open} onOpenChange={changeOpen}>
      <Popover.Trigger>
        <Button type="button" size="1" color="gray" className="status-profile-btn" aria-label="管理账号配置" title={current?.name}>
          <PersonIcon />
          <Text size="1" truncate style={{ maxWidth: "9em" }}>{current?.name ?? "账号配置"}</Text>
        </Button>
      </Popover.Trigger>
      <Popover.Content
        aria-label="账号配置"
        side="top"
        align="start"
        sideOffset={8}
        collisionPadding={8}
        size="2"
        width="248px"
        maxWidth="calc(100vw - 16px)"
        maxHeight="var(--radix-popover-content-available-height)"
      >
        <Flex direction="column" gap="2" maxHeight="inherit">
          <Text as="div" size="2" weight="medium">配置</Text>
          <Flex direction="column" gap="1" minHeight="0" overflowX="hidden" overflowY="auto">
            {profiles.map((profile) => {
              const active = profile.id === current?.id;
              return (
                <Button
                  key={profile.id}
                  type="button"
                  size="2"
                  variant="ghost"
                  color={active ? undefined : "gray"}
                  aria-current={active || undefined}
                  disabled={opening}
                  className="profile-menu-item"
                  onClick={() => void selectProfile(profile.id)}
                >
                  <Flex width="100%" minWidth="0" gap="2" align="center">
                    <Text size="2" truncate title={profile.name}>{profile.name}</Text>
                    {active && <Flex ml="auto" flexShrink="0"><CheckIcon /></Flex>}
                  </Flex>
                </Button>
              );
            })}
          </Flex>
          {error && <Text as="p" size="2" role="alert" color="red">{error}</Text>}
          {onOpenSettings && (
            <Flex direction="column" gap="2" flexShrink="0">
              <Separator size="4" />
              <Popover.Close>
                <Button type="button" size="2" variant="ghost" color="gray" className="profile-menu-item" disabled={settingsDisabled} onClick={onOpenSettings}>
                  <Flex width="100%" align="center" justify="between" gap="2">
                    <Flex align="center" gap="2"><GearIcon />设置</Flex>
                    <ChevronRightIcon />
                  </Flex>
                </Button>
              </Popover.Close>
            </Flex>
          )}
        </Flex>
      </Popover.Content>
    </Popover.Root>
  );
}
