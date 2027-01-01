export type ShareDirection = 'send' | 'receive';

/** Which half of the page was open last, so coming back shows it again. */
export const shareDirection = $state<{ current: ShareDirection }>({ current: 'send' });
