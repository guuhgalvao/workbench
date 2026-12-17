// Mailpit (phase 8): the mailbox and its counter.
import { call } from "../../lib/api";

export type MailInfo = {
  smtpPort: number;
  httpPort: number;
  url: string;
  data: string;
  phpHost: string;
  phpPort: string;
  phpOk: boolean;
};

export type Counter = { total: number; unread: number };

export const getMailInfo = () => call<MailInfo>("get_mail_info");
export const getMailCounter = () => call<Counter | null>("get_mail_counter");
export const openMailbox = () => call<void>("open_mailbox");
