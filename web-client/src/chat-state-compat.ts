import { eventSchemas } from '@boardgamers/protocol';
import { z } from 'zod';

/** Protocol 0.11 strips unknown chat:state fields before ChatController sees them.
 * Extend only this downlink schema until the protocol ships unread itself.
 * Keep the host count validated; do not make all downlink fields passthrough.
 */
export function installChatStateCompatibility() {
  const schema = eventSchemas['chat:state'];
  if (!('unread' in schema.shape)) {
    eventSchemas['chat:state'] = schema.extend({
      unread: z.number().int().nonnegative().optional(),
    });
  }
}
