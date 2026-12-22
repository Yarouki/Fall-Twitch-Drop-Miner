// The colour of a game, read from its cover. The interface is grey on its own;
// this one colour lights the bar, the controls and the glow behind the page.

import { useEffect, useState } from 'react';

import { coverUrl } from './cover';

/** Hue in degrees and chroma of an OKLCH colour. The lightness is fixed where
 *  it is written, so every game gives an accent that reads on the dark base. */
export interface GameColor {
    c: number;
    h: number;
}

/** What the interface wears without a game, or with a cover that has no colour
 *  of its own: the amber of a leaf in autumn. */
export const quietColor: GameColor = { c: 0.07, h: 72 };

const HUE_BINS = 24;
/** Below this a pixel is grey to the eye and names no hue. */
const MIN_CHROMA = 0.045;
/** Above this an accent glows on a dark screen. */
const MAX_CHROMA = 0.16;
/** The share of the cover a colour has to fill to speak for the game. */
const MIN_SHARE = 0.02;

/** How long the change of colour takes, as app.css has it for `--game`. */
const FADE_MS = 900;

/** The pixels asked for. The colour of a cover does not need more. */
const SAMPLE = { width: 52, height: 72 };

function linear(channel: number): number {
    const value = channel / 255;

    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

/** sRGB to OKLab (Björn Ottosson's matrices). */
function oklab(red: number, green: number, blue: number): [number, number, number] {
    const r = linear(red);
    const g = linear(green);
    const b = linear(blue);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);

    return [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
}

/** gameColor finds the hue that carries the most colour in the pixels (RGBA,
 *  as a canvas gives them). A cover is mostly dark ground, so grey pixels do
 *  not vote, and a strong colour counts for more than a pale one. */
export function gameColor(pixels: Uint8ClampedArray): GameColor {
    const bins = Array.from({ length: HUE_BINS }, () => ({ weight: 0, a: 0, b: 0, chroma: 0 }));
    let counted = 0;
    let colourful = 0;

    for (let index = 0; index + 3 < pixels.length; index += 4) {
        if (pixels[index + 3] < 128) {
            continue;
        }

        counted += 1;
        const [lightness, a, b] = oklab(pixels[index], pixels[index + 1], pixels[index + 2]);
        const chroma = Math.hypot(a, b);
        if (chroma < MIN_CHROMA || lightness < 0.2) {
            continue;
        }

        colourful += 1;
        const hue = (Math.atan2(b, a) / (2 * Math.PI) + 1) % 1;
        const bin = bins[Math.floor(hue * HUE_BINS) % HUE_BINS];
        bin.weight += chroma;
        bin.a += a * chroma;
        bin.b += b * chroma;
        bin.chroma += chroma * chroma;
    }

    if (counted === 0 || colourful / counted < MIN_SHARE) {
        return quietColor;
    }

    // One hue often lies on the edge of two bins, so a bin votes with its neighbours.
    const windows = bins.map((_, index) =>
        [index - 1, index, index + 1]
            .map((at) => bins[(at + HUE_BINS) % HUE_BINS])
            .reduce(
                (sum, bin) => ({
                    weight: sum.weight + bin.weight,
                    a: sum.a + bin.a,
                    b: sum.b + bin.b,
                    chroma: sum.chroma + bin.chroma,
                }),
                { weight: 0, a: 0, b: 0, chroma: 0 },
            ),
    );
    const best = windows.reduce((top, window) => (window.weight > top.weight ? window : top));

    return {
        c: Math.min(MAX_CHROMA, best.chroma / best.weight),
        h: ((Math.atan2(best.b, best.a) * 180) / Math.PI + 360) % 360,
    };
}

/** How bright the light of a cover may be at its brightest (OKLab lightness), so
 *  the quiet text reads at 4.5:1 wherever it stands on it. */
const LIGHT_LIMIT = 0.46;
/** The share of the picture that counts as its brightest part. */
const BRIGHTEST = 0.05;

/** dimmingOf returns the brightness a blurred cover is turned down to as light:
 *  1 for a dark one, less for a bright one. */
export function dimmingOf(pixels: Uint8ClampedArray): number {
    const lightness: number[] = [];
    for (let index = 0; index + 3 < pixels.length; index += 4) {
        lightness.push(oklab(pixels[index], pixels[index + 1], pixels[index + 2])[0]);
    }
    const peak = lightness.sort((a, b) => b - a)[Math.floor(lightness.length * BRIGHTEST)] ?? 0;

    // `brightness()` scales the encoded value of a pixel. Light is that value to
    // the power of 2.2, and lightness is the cube root of light.
    return peak <= LIGHT_LIMIT ? 1 : (LIGHT_LIMIT / peak) ** (3 / 2.2);
}

/** colorOf writes the colour as CSS. */
export function colorOf({ c, h }: GameColor): string {
    return `oklch(0.72 ${Number(c.toFixed(3))} ${Number(h.toFixed(1))})`;
}

/** What a cover gives the interface: its colour, and itself as light. */
interface CoverLight {
    color: GameColor;
    /** The cover blurred beyond recognition, small, as a data address. */
    light: string;
}

const quiet: CoverLight = { color: quietColor, light: '' };
const known = new Map<string, CoverLight>();

/** The side of the blurred cover. The page scales it up, and that softens it
 *  further. */
const LIGHT_SIZE = 64;

function canvasOf(width: number, height: number): CanvasRenderingContext2D | null {
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;

    return canvas.getContext('2d', { willReadFrequently: true });
}

/** Blurs the cover once. A CSS filter over the whole page would blur it again
 *  for every frame anything on the page moves. */
function lightOf(image: HTMLImageElement): string {
    const context = canvasOf(LIGHT_SIZE, LIGHT_SIZE);
    if (!context) {
        return '';
    }

    const draw = (brightness: number) => {
        context.filter = `blur(7px) saturate(1.4) brightness(${brightness.toFixed(2)})`;
        // Drawn past its edges, so the blur has no dark rim.
        context.drawImage(image, -16, -16, LIGHT_SIZE + 32, LIGHT_SIZE + 32);
    };
    draw(1);
    draw(dimmingOf(context.getImageData(0, 0, LIGHT_SIZE, LIGHT_SIZE).data));

    return context.canvas.toDataURL('image/webp', 0.9);
}

async function readCover(url: string): Promise<CoverLight> {
    const cached = known.get(url);
    if (cached) {
        return cached;
    }

    const image = new Image();
    // Twitch's image host allows every origin, and only a picture loaded with
    // CORS may be read back from a canvas.
    image.crossOrigin = 'anonymous';
    image.src = coverUrl(url, SAMPLE.width, SAMPLE.height);
    await image.decode();

    const context = canvasOf(SAMPLE.width, SAMPLE.height);
    if (!context) {
        return quiet;
    }

    context.drawImage(image, 0, 0, SAMPLE.width, SAMPLE.height);
    const pixels = context.getImageData(0, 0, SAMPLE.width, SAMPLE.height).data;
    const cover = { color: gameColor(pixels), light: lightOf(image) };
    known.set(url, cover);

    return cover;
}

/** useGameColor lights the interface with the colour of a cover and returns
 *  the cover as light for the page behind it, or "" without one. `--game` is a
 *  registered colour in app.css, so the change is a crossfade. A cover that
 *  cannot be read leaves the quiet colour. */
export function useGameColor(boxArtUrl: string): string {
    const [light, setLight] = useState('');

    useEffect(() => {
        let current = true;
        let faded: number | undefined;
        const wear = (cover: CoverLight) => {
            if (!current) {
                return;
            }

            const root = document.documentElement;
            root.style.setProperty('--game', colorOf(cover.color));
            // A control that eases its own colour would start over with every
            // step of the fade and arrive late, so it keeps still until the end.
            root.dataset.fading = '';
            faded = window.setTimeout(() => delete root.dataset.fading, FADE_MS);
            setLight(cover.light);
        };

        (boxArtUrl === '' ? Promise.resolve(quiet) : readCover(boxArtUrl)).then(wear).catch(() => wear(quiet));

        return () => {
            current = false;
            window.clearTimeout(faded);
            delete document.documentElement.dataset.fading;
        };
    }, [boxArtUrl]);

    return light;
}
