/** Replace only the named map option, retaining other options and their order. */
export function replaceMapOption(options = [], mapOption) {
  if (mapOption?.name !== 'map' || mapOption.type !== 'select' || mapOption.default !== 'Standard')
    throw new Error('The map setup option must be a select defaulting to Standard');
  if (JSON.stringify(mapOption.requiredPlayers) !== JSON.stringify([2, 3, 4]))
    throw new Error('Map layouts support exactly 2–4 players');
  if (
    JSON.stringify(mapOption.items?.map((item) => item.name)) !== JSON.stringify(['Standard', 'CommunityV1'])
  )
    throw new Error('Unexpected map setup choices');
  let replaced = false;
  const result = [];
  for (const option of options) {
    if (option.name !== 'map') result.push(option);
    else if (!replaced) {
      result.push(mapOption);
      replaced = true;
    }
  }
  if (!replaced) result.push(mapOption);
  return result;
}

/** Never publish a local draft link by accident. */
export function assertMapOptionReady(option) {
  replaceMapOption([], option);
  if (
    typeof option.label !== 'string' ||
    /PENDING_LOCAL/.test(option.label) ||
    !option.label.includes('[guide](https://boardgamers.space/page/clash/alternative-maps)') ||
    !option.label.includes(
      '[discussion](https://boardgamers.space/discussions/maps-for-6-players-awC_Mf9nYN_yeS45?p=7)',
    )
  )
    throw new Error('Finalize the BGS community-map guide URL before publishing the map option');
}
