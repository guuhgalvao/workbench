// Sample data for `npm run dev`: the E-mail screen (Mailpit, phase 8). Loaded
// by lib/mock.ts, only in a plain browser.
import { root, svcState, UNHANDLED } from "../../lib/mock";

let mailUnread = 3;

export async function mailMock(cmd: string, _args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "open_mailbox":
      return null;
    case "get_mail_info":
      return {
        smtpPort: 1025,
        httpPort: 8025,
        url: "http://127.0.0.1:8025/",
        data: `${root}\\data\\mailpit`,
        phpHost: "localhost",
        phpPort: "25",
        phpOk: false,
      };
    case "get_mail_counter":
      if (svcState.mailpit !== "running") return null;
      mailUnread = Math.min(mailUnread + (Math.random() < 0.2 ? 1 : 0), 99);
      return { total: 12 + mailUnread, unread: mailUnread };
    default:
      return UNHANDLED;
  }
}
