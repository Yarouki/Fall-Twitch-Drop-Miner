// What moves for as long as the window is open moves in steps of a sixtieth of a
// second (app.css). Two of them that began some milliseconds apart would step in
// different pictures, and the window would be drawn for each. So all of them
// count from the same moment.

import { onSight, seen } from './seen';

/** The keyframes made of such steps. */
const STEPPED = ['equalize', 'breathe'];

function align(animation: Animation): void {
    if ('animationName' in animation && STEPPED.includes(String(animation.animationName))) {
        animation.startTime = 0;
    }
}

/** Puts every stepped animation on the common beat: when it begins, and when all of
 *  them go on after nobody saw the window. */
export function keepOneBeat(): void {
    document.addEventListener('animationstart', ({ target }) => {
        if (target instanceof Element) {
            target.getAnimations().forEach(align);
        }
    });
    onSight(() => {
        if (seen()) {
            document.getAnimations().forEach(align);
        }
    });
}
