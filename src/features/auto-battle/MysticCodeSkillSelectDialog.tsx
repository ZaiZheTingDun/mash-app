import { useMemo, useState } from "react";
import { Button, Dialog, Flex, Text, TextField } from "@radix-ui/themes";
import { CheckIcon, MagnifyingGlassIcon } from "@radix-ui/react-icons";
import { convertFileSrc } from "../../tauri";
import type { MysticCodeSkillOption } from "./autoBattleModel";

interface Props {
  onOpenChange: (open: boolean) => void;
  options: MysticCodeSkillOption[];
  selectedIconKeys: string[];
  onConfirm: (iconKeys: string[]) => void;
}

function optionCodeSummary(option: MysticCodeSkillOption): string {
  return option.codeNames.length > 3
    ? `${option.codeNames.slice(0, 3).join("、")} 等 ${option.codeNames.length} 个礼装`
    : option.codeNames.join("、");
}

/** Multi-select picker for mystic-code skills, modeled after the servant dialog. */
export function MysticCodeSkillSelectDialog({
  onOpenChange,
  options,
  selectedIconKeys,
  onConfirm,
}: Props) {
  const [query, setQuery] = useState("");
  const [checked, setChecked] = useState<string[]>(selectedIconKeys);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return options;
    return options.filter((option) =>
      [option.label, option.iconKey, option.codeNames.join(" ")]
        .join(" ")
        .toLowerCase()
        .includes(needle)
    );
  }, [options, query]);

  const toggle = (iconKey: string) =>
    setChecked((current) =>
      current.includes(iconKey)
        ? current.filter((key) => key !== iconKey)
        : [...current, iconKey]
    );

  return (
    <Dialog.Root open onOpenChange={onOpenChange}>
      <Dialog.Content maxWidth="640px" className="servant-dialog">
        <Dialog.Title size="4">选择禁用的御主礼装技能</Dialog.Title>
        <Dialog.Description size="2" color="gray">
          按技能图标禁用；同一图标的技能会一起跳过，例如「换人 / Order Change」。
        </Dialog.Description>

        <Flex align="center" gap="2" className="servant-search-row">
          <TextField.Root
            className="servant-search"
            placeholder="搜索技能或礼装名称..."
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          >
            <TextField.Slot>
              <MagnifyingGlassIcon />
            </TextField.Slot>
          </TextField.Root>
        </Flex>

        <div className="auto-battle-skill-dialog-scroll">
          {filtered.length === 0 ? (
            <Flex align="center" justify="center" py="6">
              <Text size="2" color="gray">
                未找到匹配的技能
              </Text>
            </Flex>
          ) : (
            <div
              className="auto-battle-skill-dialog-grid"
              role="listbox"
              aria-label="御主礼装技能列表"
              aria-multiselectable="true"
            >
              {filtered.map((option) => {
                const selected = checked.includes(option.iconKey);
                return (
                  <button
                    key={option.iconKey}
                    type="button"
                    role="option"
                    aria-selected={selected}
                    aria-label={option.label}
                    className={`auto-battle-skill-option${selected ? " selected" : ""}`}
                    onClick={() => toggle(option.iconKey)}
                  >
                    <span className="auto-battle-skill-option-icon">
                      {option.iconPath ? (
                        <img src={convertFileSrc(option.iconPath)} alt="" />
                      ) : (
                        <span aria-hidden>技</span>
                      )}
                      {selected && (
                        <span className="auto-battle-skill-option-check" aria-hidden>
                          <CheckIcon />
                        </span>
                      )}
                    </span>
                    <span className="auto-battle-skill-option-copy">
                      <span className="auto-battle-skill-option-name">{option.label}</span>
                      <span className="auto-battle-skill-option-codes">
                        {optionCodeSummary(option)}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <Flex align="center" justify="between" gap="3" mt="3">
          <Text size="2" color="gray">
            已选 {checked.length} 个技能
          </Text>
          <Flex gap="2">
            <Button variant="soft" color="gray" onClick={() => onOpenChange(false)}>
              取消
            </Button>
            <Button
              onClick={() => {
                onConfirm(checked);
                onOpenChange(false);
              }}
            >
              确定
            </Button>
          </Flex>
        </Flex>
      </Dialog.Content>
    </Dialog.Root>
  );
}
