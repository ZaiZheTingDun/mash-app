import { AlertDialog as Alert, Dialog as Modal } from "@radix-ui/themes";
import { Actions, AlertContent, AlertTitle, ModalContent, Title } from "./MashDialogParts";

export { ConfirmationDialog, PickerHeader } from "./MashDialogParts";

export const Dialog = { ...Modal, Content: ModalContent, Title, Actions };
export const AlertDialog = { ...Alert, Content: AlertContent, Title: AlertTitle, Actions };
