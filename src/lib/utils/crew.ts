import bricksEmpty from '../assets/crew/bricks-empty.webp';
import bricksIdle from '../assets/crew/bricks-idle.webp';
import dustyIdle from '../assets/crew/dusty-idle.webp';
import dustyWalk from '../assets/crew/dusty-walk.webp';
import hootIdle from '../assets/crew/hoot-idle.webp';
import hootWatch from '../assets/crew/hoot-watch.webp';
import tallyCount from '../assets/crew/tally-count.webp';
import tallyIdle from '../assets/crew/tally-idle.webp';
import twigIdle from '../assets/crew/twig-idle.webp';
import twigWalk from '../assets/crew/twig-walk.webp';

/** The five who do the work (#579, #640). Each owns one section of the app. */
export type CrewName = 'dusty' | 'bricks' | 'twig' | 'tally' | 'hoot';
export type CrewMotion = 'idle' | 'work';

/** A strip of 12 frames, baked by `design/crew/bake.mjs`. */
export const CREW_STRIPS: Readonly<Record<CrewName, Readonly<Record<CrewMotion, string>>>> = {
  dusty: { idle: dustyIdle, work: dustyWalk },
  bricks: { idle: bricksIdle, work: bricksEmpty },
  twig: { idle: twigIdle, work: twigWalk },
  tally: { idle: tallyIdle, work: tallyCount },
  hoot: { idle: hootIdle, work: hootWatch },
};
