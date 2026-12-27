/** The same direction, above -180° and up to 180°. */
export const direction = (degrees: number) => 180 - ((((180 - degrees) % 360) + 360) % 360)
