import {
    AlertDialog,
    AlertDialogBackdrop,
    AlertDialogClose,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogTitle,
    createConfirm,
} from '@ui-sdk/react/alert-dialog';
import { toast } from '@ui-sdk/react/toast';

import { useT } from '../i18n';
import { translate } from '../lang';
import { signOut } from '../lib/session';

const ask = createConfirm<null>();

/** Signs out after a question. The window turns to the sign-in screen at once,
 *  so the outcome goes into a toast, which outlives the page. */
export async function signOutWithQuestion(): Promise<void> {
    if (!(await ask(null))) {
        return;
    }

    try {
        const notice = await signOut();
        if (notice) {
            toast.warning(translate(notice));
        } else {
            toast.success(translate('settings.signedOut'));
        }
    } catch (problem) {
        toast.error(
            problem instanceof Error && problem.message !== '' ? problem.message : translate('settings.signOutFailed'),
        );
    }
}

/** The question itself, over a dimmed window. It stands once at the root, so
 *  the account menu and the settings ask the same one. */
export default function SignOutDialog() {
    const t = useT();

    return (
        <AlertDialog controller={ask.controller}>
            <AlertDialogBackdrop />
            <AlertDialogContent>
                <AlertDialogTitle>{t('settings.signOutConfirm')}</AlertDialogTitle>
                <AlertDialogDescription>{t('settings.signOutDescription')}</AlertDialogDescription>
                <div>
                    <AlertDialogClose>{t('common.cancel')}</AlertDialogClose>
                    <AlertDialogClose value="confirm">{t('settings.signOut')}</AlertDialogClose>
                </div>
            </AlertDialogContent>
        </AlertDialog>
    );
}
