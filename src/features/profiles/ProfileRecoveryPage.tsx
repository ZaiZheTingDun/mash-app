import { useEffect, useState } from "react";
import { Button, Flex, Heading, Text, Theme } from "@radix-ui/themes";
import { invoke } from "../../tauri";
import type { Profile } from "../../types/profile";

interface StartupProfileRecovery {
  failedProfileId: string;
  error: string;
}

export function ProfileRecoveryPage() {
  const [recovery, setRecovery] = useState<StartupProfileRecovery>();
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string>();
  const appearance = window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";

  useEffect(() => {
    let active = true;
    void invoke<StartupProfileRecovery>("get_startup_profile_recovery").then((details) => {
      if (active) setRecovery(details);
    }).catch((reason: unknown) => { if (active) setError(String(reason)); });
    void invoke<Profile[]>("list_profiles").then((entries) => {
      if (active) setProfiles(entries);
    }).catch((reason: unknown) => { if (active) setError(String(reason)); });
    return () => { active = false; };
  }, []);

  const open = async (id: string) => {
    setOpening(true);
    setError(undefined);
    try {
      await invoke("open_profile", { id });
    } catch (reason) {
      setError(String(reason));
    } finally {
      setOpening(false);
    }
  };

  return (
    <Theme appearance={appearance} accentColor="blue" grayColor="slate">
      <Flex asChild direction="column" gap="3" p="4">
        <main>
          <Heading as="h1" size="4">无法打开默认账号</Heading>
          {recovery && <Text as="p" size="2" style={{ overflowWrap: "anywhere" }}>{recovery.error}</Text>}
          <Flex asChild direction="column" gap="2" m="0" p="0">
            <ul aria-label="账号配置" style={{ listStyle: "none" }}>
              {profiles.map((profile) => {
                const action = profile.id === recovery?.failedProfileId ? "重试" : "打开";
                return (
                  <Flex asChild key={profile.id} align="center" justify="between" gap="3">
                    <li>
                      <Text size="2" style={{ overflowWrap: "anywhere" }}>{profile.name}</Text>
                      <Button type="button" size="2" variant="soft" disabled={opening}
                        aria-label={`${action} ${profile.name}`} onClick={() => void open(profile.id)}>
                        {action}
                      </Button>
                    </li>
                  </Flex>
                );
              })}
            </ul>
          </Flex>
          {error && <Text as="p" size="2" role="alert" color="red" style={{ overflowWrap: "anywhere" }}>{error}</Text>}
        </main>
      </Flex>
    </Theme>
  );
}
