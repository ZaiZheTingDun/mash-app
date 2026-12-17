import { Dialog } from "../../components/common/MashDialog";
import { Button, Text, TextArea } from "@radix-ui/themes";
import type { useFormationShare } from "./useFormationShare";

export function FormationShareFeedback({ message, error, content, close }: ReturnType<typeof useFormationShare>) {
  return <>
    {error && <Text size="1" color="red" role="alert">{error}</Text>}
    {content && <Dialog.Root open onOpenChange={(open) => { if (!open) close(); }}>
      <Dialog.Content maxWidth="560px">
        <Dialog.Title mb="2">分享编队</Dialog.Title>
        <Dialog.Description size="2" color="gray" mb="4">
          {content.copied ? "分享码已复制，也可以选中下方文本手动复制。" : "未能写入剪贴板，请选中下方完整文本后复制。"}
        </Dialog.Description>
        <TextArea aria-label="可手动复制的分享码" className="formation-share-code" readOnly value={content.code} rows={5} onFocus={(event) => event.target.select()} />
        <Dialog.Actions mt="4">
          {message && <Text size="1" color="gray" role="status" mr="auto">{message}</Text>}
          <Button type="button" onClick={close}>关闭</Button>
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>}
  </>;
}
