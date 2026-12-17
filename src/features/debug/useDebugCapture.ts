import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "../../tauri";
import { debugTiming } from "./debugTiming";
import type { DebugCaptureResult, DebugLog, DebugStreamFrameResultDto, DebugStreamStatusDto } from "./debugTypes";

export function useDebugCapture(log: DebugLog) {
  const [capture, setCapture] = useState<DebugCaptureResult | null>(null);
  const [liveFrame, setLiveFrame] = useState<DebugStreamFrameResultDto | null>(
    null
  );
  const [streamStatus, setStreamStatus] = useState<DebugStreamStatusDto | null>(
    null
  );
  const [connectingStream, setConnectingStream] = useState(false);
  const [disconnectingStream, setDisconnectingStream] = useState(false);
  const [cacheBuster, setCacheBuster] = useState(0);
  const [capturing, setCapturing] = useState(false);
  const [dynamicCapture, setDynamicCapture] = useState(false);
  const [dynamicCapturePaused, setDynamicCapturePaused] = useState(false);
  const capturePollingInFlight = useRef(false);

  const takeSnapshot = useCallback(async () => {
    setCapturing(true);
    log("调用 debug_capture…");
    try {
      const result = await debugTiming.run("截取画面", () =>
        invoke<DebugCaptureResult>("debug_capture")
      );
      setCapture(result);
      setLiveFrame(null);
      setCacheBuster(Date.now());
      log(
        `截图成功 | 画面 = ${result.screen} (score=${result.score.toFixed(3)})` +
          (result.screenSize
            ? ` | 设备 = ${result.screenSize.w}×${result.screenSize.h}`
            : "")
      );
      return result;
    } catch (err) {
      log(`debug_capture 失败: ${err}`, "error");
    } finally {
      setCapturing(false);
    }
  }, [log]);

  const pickImage = useCallback(async () => {
    log("调用 debug_pick_image…");
    try {
      const result = await invoke<DebugCaptureResult | null>("debug_pick_image");
      if (!result) {
        log("已取消载入截图");
        return null;
      }
      setCapture(result);
      setLiveFrame(null);
      setCacheBuster(Date.now());
      return result;
    } catch (err) {
      log(`debug_pick_image 失败: ${err}`, "error");
      return null;
    }
  }, [log]);

  const handleConnectStream = useCallback(async () => {
    setConnectingStream(true);
    log("连接 scrcpy debug 视频流…");
    try {
      const status = await debugTiming.run("连接视频流", () =>
        invoke<DebugStreamStatusDto>("debug_stream_connect")
      );
      setStreamStatus(status);
      log(
        status.screenSize
          ? `scrcpy 已连接 | ${status.screenSize.w}×${status.screenSize.h}`
          : "scrcpy 已连接"
      );
    } catch (err) {
      log(`连接 scrcpy 失败: ${err}`, "error");
    } finally {
      setConnectingStream(false);
    }
  }, [log]);

  const resetStream = useCallback((status: DebugStreamStatusDto | null = null) => {
    setStreamStatus(status);
    setDynamicCapture(false);
    setLiveFrame(null);
  }, []);

  const disconnectStream = useCallback(async () => {
    setDisconnectingStream(true);
    log("断开 scrcpy debug 视频流…");
    try {
      const status = await debugTiming.run("断开视频流", () =>
        invoke<DebugStreamStatusDto>("debug_stream_disconnect")
      );
      resetStream(status);
      log("scrcpy 已断开");
      return true;
    } catch (err) {
      log(`断开 scrcpy 失败: ${err}`, "error");
      return false;
    } finally {
      setDisconnectingStream(false);
    }
  }, [log, resetStream]);

  const handleToggleDynamicCapture = useCallback(() => {
    setDynamicCapture((enabled) => {
      const next = !enabled;
      if (next) {
        setDynamicCapturePaused(false);
      }
      log(next ? "动态画面读取已开启，每 0.2 秒刷新" : "动态画面读取已停止");
      return next;
    });
  }, [log]);

  const handleToggleDynamicCapturePaused = useCallback(() => {
    setDynamicCapturePaused((paused) => {
      const next = !paused;
      log(next ? "动态画面读取已暂停" : "动态画面读取已继续");
      return next;
    });
  }, [log]);

  useEffect(() => {
    if (!dynamicCapture || dynamicCapturePaused) return;

    let cancelled = false;
    const poll = async () => {
      if (capturePollingInFlight.current) return;
      capturePollingInFlight.current = true;
      try {
        const frame = await debugTiming.run(
          "动态取帧",
          () =>
            invoke<DebugStreamFrameResultDto>("debug_stream_frame", {
              detectScreen: false,
            }),
          { replace: true }
        );
        if (cancelled) return;
        setLiveFrame(frame);
        setStreamStatus({
          connected: true,
          screenSize: { w: frame.width, h: frame.height },
        });
      } catch (err) {
        if (!cancelled) {
          log(`动态画面读取失败: ${err}`, "error");
          setDynamicCapture(false);
        }
      } finally {
        capturePollingInFlight.current = false;
      }
    };

    poll();
    const intervalId = window.setInterval(poll, 200);
    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
    };
  }, [dynamicCapture, dynamicCapturePaused, log]);

  const imageSrc = liveFrame
    ? `data:image/jpeg;base64,${liveFrame.jpegBase64}`
    : capture
      ? `${convertFileSrc(capture.imagePath)}?t=${cacheBuster}`
      : null;

  return {
    capture, liveFrame, imageSrc, streamStatus,
    capturing, connectingStream, disconnectingStream, dynamicCapture, dynamicCapturePaused,
    takeSnapshot, pickImage, handleConnectStream, disconnectStream, resetStream,
    handleToggleDynamicCapture, handleToggleDynamicCapturePaused,
  };
}
