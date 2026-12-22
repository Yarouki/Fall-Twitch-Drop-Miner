import { AnimatePresence, motion } from 'motion/react';

/** The cover of the game as light behind the page. It is strong on the page
 *  that shows the game and a trace on the others. It scrolls away with the top
 *  of the page: the lists below are read on the plain ground. */
export default function Ambience({ light, strong }: { light: string; strong: boolean }) {
    return (
        <div aria-hidden className="pointer-events-none absolute top-0 right-0 left-56 h-[85vh] overflow-hidden">
            <div
                className={`absolute inset-0 mask-[linear-gradient(to_bottom,black,transparent)] transition-opacity duration-700 ${strong ? '' : 'opacity-35'}`}
            >
                <div className="glow absolute inset-0" />
                <AnimatePresence>
                    {light === '' ? null : (
                        <motion.img
                            key={light}
                            src={light}
                            alt=""
                            initial={{ opacity: 0 }}
                            animate={{ opacity: 0.42 }}
                            exit={{ opacity: 0 }}
                            transition={{ duration: 1.1 }}
                            className="absolute inset-0 size-full"
                        />
                    )}
                </AnimatePresence>
            </div>
            {/* Light this wide shows its steps on a dark screen. Fine grain hides them. */}
            <div className="grain absolute inset-0 mask-[linear-gradient(to_bottom,black,transparent)]" />
        </div>
    );
}
