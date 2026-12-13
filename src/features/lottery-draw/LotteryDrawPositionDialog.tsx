import { Dialog } from "../../components/common/MashDialog";
import { useEffect, useRef, useState, type MouseEvent } from "react";
import { Button, Flex, Text } from "@radix-ui/themes";
import { TaskSecondaryActionButton } from "../../components/common/TaskSecondaryActionButton";
import { invoke } from "../../tauri";
import type { LotteryDrawPosition } from "../../types/lotteryDraw";

export function LotteryDrawPositionDialog() {
  const [open, setOpen] = useState(false);
  const [image, setImage] = useState<string | null>(null);
  const [position, setPosition] = useState<LotteryDrawPosition | null>(null);
  const [captureError, setCaptureError] = useState("");
  const [positionError, setPositionError] = useState("");
  const [saving, setSaving] = useState(false);
  const [retryPoint, setRetryPoint] = useState<LotteryDrawPosition | null>(null);
  const request = useRef(0);

  useEffect(() => () => { request.current += 1; }, []);

  async function capture() {
    const id = ++request.current;
    setImage(null);
    setPosition(null);
    setCaptureError("");
    setPositionError("");
    setRetryPoint(null);
    const [frame, saved] = await Promise.allSettled([
      invoke<string>("capture_lottery_draw_screen"),
      invoke<LotteryDrawPosition | null>("get_lottery_draw_position"),
    ]);
    if (id !== request.current) return;
    if (frame.status === "fulfilled") {
      setImage(frame.value);
    } else {
      setCaptureError(`读取游戏画面失败：${String(frame.reason)}`);
    }
    if (saved.status === "fulfilled") {
      setPosition(saved.value);
    } else {
      setPositionError(`读取已保存位置失败：${String(saved.reason)}`);
    }
  }

  function changeOpen(next: boolean) {
    if (saving) return;
    setOpen(next);
    if (next) {
      void capture();
    } else {
      request.current += 1;
    }
  }

  async function save(point: LotteryDrawPosition) {
    const id = request.current;
    setSaving(true);
    setPositionError("");
    setRetryPoint(null);
    try {
      await invoke<LotteryDrawPosition>("save_lottery_draw_position", { point });
      if (id === request.current) setOpen(false);
    } catch (error) {
      if (id !== request.current) return;
      setRetryPoint(point);
      setPositionError(`保存位置失败：${String(error)}`);
    } finally {
      if (id === request.current) setSaving(false);
    }
  }

  function selectPosition(event: MouseEvent<HTMLImageElement>) {
    if (saving) return;
    const { left, top, width, height } = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - left) / width;
    const y = (event.clientY - top) / height;
    if (x >= 0 && x <= 1 && y >= 0 && y <= 1) void save({ x, y });
  }

  return (
    <Dialog.Root open={open} onOpenChange={changeOpen}>
      <Dialog.Trigger>
        <TaskSecondaryActionButton label="选择位置" eyebrow="POSITION" />
      </Dialog.Trigger>
      <Dialog.Content maxWidth="880px">
        <Dialog.Title>选择抽取位置</Dialog.Title>
        <Dialog.Description size="2">
          点击抽取前和结果页都能生成奖励的位置。点击画面即保存。
        </Dialog.Description>
        <Flex direction="column" gap="3" mt="4">
          {image ? (
            <div className="lottery-position-preview">
              <img
                src={image}
                alt="游戏画面"
                draggable={false}
                onClick={selectPosition}
                onError={() => {
                  setImage(null);
                  setCaptureError("无法显示游戏画面");
                }}
              />
              {position && (
                <span
                  role="img"
                  aria-label="已保存的位置"
                  className="lottery-position-marker"
                  style={{ left: `${position.x * 100}%`, top: `${position.y * 100}%` }}
                />
              )}
            </div>
          ) : !captureError && <Text role="status">正在读取游戏画面…</Text>}
          {captureError && <Text role="alert" color="red">{captureError}</Text>}
          {positionError && <Text role="alert" color="red">{positionError}</Text>}
          {saving && <Text role="status">正在保存位置…</Text>}
        </Flex>
        <Dialog.Actions mt="4">
          <Dialog.Close>
            <Button variant="soft" color="gray" disabled={saving}>取消</Button>
          </Dialog.Close>
          {captureError && (
            <Button onClick={() => void capture()}>重新截图</Button>
          )}
          {retryPoint && (
            <Button onClick={() => void save(retryPoint)}>重试保存</Button>
          )}
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>
  );
}
