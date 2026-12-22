import { motion } from 'motion/react';
import { useEffect, useRef, useState } from 'react';

import { LeafShape } from './FallLogo';
import { useMotion } from '../lib/motion';

const LEAVES = 16;
const SECONDS = 3.4;

interface Leaf {
    id: number;
    left: number;
    size: number;
    delay: number;
    sway: number;
    turn: number;
    opacity: number;
}

function gust(): Leaf[] {
    return Array.from({ length: LEAVES }, (_, id) => ({
        id,
        left: Math.random() * 100,
        size: 18 + Math.random() * 26,
        delay: Math.random() * 0.9,
        sway: (Math.random() - 0.5) * 180,
        turn: (Math.random() - 0.5) * 420,
        opacity: 0.35 + Math.random() * 0.5,
    }));
}

/** A handful of leaves in the colour of the game, once for every claimed drop.
 *  `claimed` is the count of claims; only a rise while the page is open counts,
 *  so opening the page celebrates nothing. */
export default function FallingLeaves({ claimed }: { claimed: number }) {
    const moving = useMotion();
    const seen = useRef(claimed);
    const [leaves, setLeaves] = useState<Leaf[]>([]);

    useEffect(() => {
        const before = seen.current;
        seen.current = claimed;
        if (claimed <= before || !moving) {
            return;
        }

        setLeaves(gust());
        const timer = window.setTimeout(() => setLeaves([]), (SECONDS + 1.2) * 1000);

        return () => window.clearTimeout(timer);
    }, [claimed, moving]);

    return (
        <div aria-hidden className="pointer-events-none fixed inset-y-0 right-0 left-56 z-20 overflow-hidden">
            {leaves.map((leaf) => (
                <motion.span
                    key={leaf.id}
                    className="absolute top-0 text-accent"
                    style={{ left: `${leaf.left}%`, width: leaf.size }}
                    initial={{ y: -60, x: 0, rotate: 0, opacity: 0 }}
                    animate={{
                        y: '105vh',
                        x: [0, leaf.sway, leaf.sway * 0.2, leaf.sway * 0.9],
                        rotate: leaf.turn,
                        opacity: [0, leaf.opacity, leaf.opacity, 0],
                    }}
                    transition={{ duration: SECONDS, delay: leaf.delay, ease: 'easeIn' }}
                >
                    <LeafShape />
                </motion.span>
            ))}
        </div>
    );
}
