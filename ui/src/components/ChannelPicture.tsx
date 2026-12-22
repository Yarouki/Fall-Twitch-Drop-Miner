import { ChannelAvatar } from './ui';
import { useFaces, type ChannelRef } from '../lib/faces';
import { largePicture } from '../lib/twitch';

/** The picture of a channel, wherever one is named. The first letter of its
 *  name stands in while Twitch answers, or when it has no picture. */
export default function ChannelPicture({
    channel,
    name,
    className,
    large = false,
    live,
}: {
    channel: ChannelRef;
    name: string;
    className?: string;
    /** Drawn larger than the 70 pixels a list needs. */
    large?: boolean;
    /** Adds the mark of a live or an offline channel to the corner. */
    live?: boolean;
}) {
    const url = useFaces([channel])(channel)?.profile_image_url ?? '';
    const picture = <ChannelAvatar url={large ? largePicture(url) : url} name={name} className={className} />;

    if (live === undefined) {
        return picture;
    }

    return (
        <span className="relative shrink-0">
            {picture}
            <span
                aria-hidden
                className={`absolute -right-px -bottom-px size-2.5 rounded-full border-2 border-canvas ${live ? 'bg-success' : 'bg-track'}`}
            />
        </span>
    );
}
