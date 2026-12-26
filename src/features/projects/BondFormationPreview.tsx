import { AlertDialog } from "../../components/common/MashDialog";
import { Button, Text } from "@radix-ui/themes";
import { ImageIcon, MinusCircledIcon, PersonIcon, StarFilledIcon, StarIcon } from "@radix-ui/react-icons";
import mlbIcon from "../../../src-tauri/resources/images/icon_mlb_mark.png";
import { BondBonusLink } from "./BondBonusLink";
import { BondRankDialog } from "./BondRankDialog";
import type { AutofillSlot, PriorityMember } from "../../types/bondAutofill";
import type { Servant } from "../../types/servant";
import { useCeCards } from "../team/contentGridAssets";
import { useServantFaceImages } from "../team/useServantFaceImages";

interface Props {
  onConfirmMashPaladin: () => void;
  onPriorityChange: (member: PriorityMember) => void;
  onExclude: (servantId: number) => void;
  onSaveRank: (servantId: number, rank: number | null) => Promise<void>;
  focusExclusions: () => void;
  busy: boolean;
  computing: boolean;
  ceName: (id: number) => string;
  slots: AutofillSlot[];
  members: (Servant | null)[];
  names: string[];
  equipment: EquipmentDisplay[];
  rewards: (EquipmentDisplay | null)[];
}

interface EquipmentDisplay {
  ids: number[];
  label: string;
  mlb: boolean;
  added?: boolean;
}

function EquipmentCard({ ce, card, support, added }: {
  ce: EquipmentDisplay;
  card: string | null | undefined;
  support: boolean;
  added?: boolean;
}) {
  return <div className="bond-item" data-added={added || undefined}>
    <div className="bond-thumb">
      {card ? <img className="bond-art" src={card} alt="" /> : <ImageIcon aria-hidden="true" />}
      {ce.ids.length > 0 && ce.mlb && <img className="bond-mlb" src={mlbIcon} alt={support ? "要求满破" : "满破"} />}
      {added && <span className="bond-tag">新</span>}
    </div>
    <span className="bond-item-name" title={ce.label}>{ce.label}</span>
  </div>;
}

export function BondFormationPreview({ slots, members, names, equipment, rewards, ceName, busy, computing,
  onPriorityChange, onExclude, onSaveRank, onConfirmMashPaladin, focusExclusions }: Props) {
  const faces = useServantFaceImages(members);
  const cards = useCeCards([...equipment, ...rewards].flatMap((e) => e?.ids.slice(0, 1) ?? []));

  return <table className="bond-team" aria-label="补全预览" aria-busy={computing}>
    <colgroup><col className="bond-member-col" /><col /><col /><col className="bond-rate-col" /></colgroup>
    <thead><tr><th scope="col">从者</th><th scope="col">普通礼装</th><th scope="col">报酬提升礼装</th><th scope="col">牵绊加成</th></tr></thead>
    <tbody>{slots.map((slot, i) => {
      const member = members[i];
      const face = member && faces[member.variantKey];
      const ce = equipment[i];
      const reward = rewards[i];
      const { servantId, bond, priority } = slot;
      return <tr key={slot.id} data-priority={priority || undefined}>
        <th scope="row"><div className="bond-member">
          <span className="bond-slot-number">{i + 1}</span>
          <div className="bond-item" data-added={slot.addedMember || undefined}>
            <div className="bond-thumb">
              {face ? <img className="bond-art" src={face} alt="" /> : <PersonIcon aria-hidden="true" />}
              {slot.support && <span className="bond-tag bond-support" aria-label="助战">助</span>}
              {slot.addedMember && <span className="bond-tag">新</span>}
            </div>
            <div className="bond-member-label">
              <div className="bond-member-title">
                <div className="bond-member-info">
                  <span className="bond-item-name" title={names[i]}>{names[i]}</span>
                  {slot.addedMember && !slot.support && (
                    <Text size="1" color={slot.addedGrand ? "gold" : "gray"}>{slot.addedGrand ? "冠位" : "普通"}</Text>
                  )}
                </div>
                {slot.addedMember && !slot.support && servantId === 1 && (
                  slot.variant === "1:3" ? <Text size="1" color="gray">圣骑士 · 16 Cost</Text> :
                  <AlertDialog.Root>
                    <AlertDialog.Trigger>
                      <Button size="1" variant="soft" disabled={busy}>更改 Cost</Button>
                    </AlertDialog.Trigger>
                    <AlertDialog.Content maxWidth="380px">
                      <AlertDialog.Title>更改玛修 Cost</AlertDialog.Title>
                      <AlertDialog.Description size="2">将玛修从普通形态（0 Cost）更改为圣骑士形态（16 Cost），并重新计算补全方案？</AlertDialog.Description>
                      <AlertDialog.Actions mt="4">
                        <AlertDialog.Cancel><Button variant="soft" color="gray">取消</Button></AlertDialog.Cancel>
                        <AlertDialog.Action><Button onClick={onConfirmMashPaladin}>更改并重新计算</Button></AlertDialog.Action>
                      </AlertDialog.Actions>
                    </AlertDialog.Content>
                  </AlertDialog.Root>
                )}
              </div>
              {!slot.support && servantId != null && <div className="bond-member-actions">
                {slot.addedMember
                  ? <Button size="1" variant="ghost" color="gray" disabled={busy}
                    aria-label={`排除${names[i]}`} onClick={() => onExclude(servantId)}><MinusCircledIcon />排除</Button>
                  : <Button size="1" variant="ghost" color={priority ? undefined : "gray"} disabled={busy && !computing}
                    aria-pressed={priority} aria-label={`${names[i]}优先`}
                    onClick={() => onPriorityChange({ slotId: slot.id, servantId })}>
                    {priority ? <><StarFilledIcon />已优先</> : <><StarIcon />优先</>}
                  </Button>}
                {bond && <BondRankDialog key={servantId} name={names[i]} face={face} bond={bond} disabled={busy}
                  onSave={rank => onSaveRank(servantId, rank)} fallbackFocus={focusExclusions} />}
              </div>}
            </div>
          </div>
        </div>
          {slot.grandNotice && <Text as="div" size="1" color="orange" className="bond-grand-notice">
            {slot.grandNotice}
          </Text>}
        </th>
        <td><EquipmentCard ce={ce} card={cards[ce.ids[0]]} support={slot.support} added={slot.addedCe} /></td>
        <td>{reward && <EquipmentCard ce={reward} card={cards[reward.ids[0]]} support={slot.support} added={reward.added} />}</td>
        <td className="bond-rate">
          {bond && bond.state !== "earning"
            ? <Text size="1" color="gray" title={slot.note ?? undefined}>{bond.state === "capped" ? "已满" : "上限待定"}</Text>
            : slot.after > 0
            ? <BondBonusLink slot={slot} name={names[i]} names={names} equipment={equipment} ceName={ceName} />
            : <span aria-label={slot.support ? "助战自身不计收益" : slot.note ?? "无可计入收益"}>—</span>}
        </td>
      </tr>;
    })}</tbody>
  </table>;
}
