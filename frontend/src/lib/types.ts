// Shapes returned by the KeepSafe API (`docs/openapi.yaml` is the source of truth).

export type WarrantyStatus = 'unknown' | 'active' | 'expiring_soon' | 'expired';
export type DocumentCategory = 'receipt' | 'warranty_card' | 'manual' | 'other_safe';

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}

export interface UserView {
  id: string;
  email: string;
  timezone: string;
  email_verified_at: string | null;
  last_login_at: string | null;
  created_at: string;
  two_factor: boolean;
}

export interface SessionView {
  id: string;
  created_at: string;
  last_seen_at: string;
  expires_at: string;
  current: boolean;
}

export interface ItemView {
  id: string;
  name: string;
  description: string | null;
  purchased_on: string | null;
  price: string | null;
  currency: string;
  merchant: string | null;
  created_at: string;
  updated_at: string;
}

export interface DocumentView {
  id: string;
  title: string;
  category: DocumentCategory | string;
  notes: string | null;
  item_id: string | null;
  item_name: string | null;
  file_id: string;
  status: string;
  original_filename: string | null;
  content_type: string | null;
  size_bytes: number | null;
  sha256_hex: string | null;
  scan_result: string | null;
  scan_at: string | null;
  created_at: string;
  updated_at: string;
  upload_url?: string;
}

export interface LinkedWarrantyView {
  id: string;
  provider: string | null;
  end_date: string | null;
  status: WarrantyStatus;
}

export interface DocumentDetailView extends DocumentView {
  linked_warranties: LinkedWarrantyView[];
}

export interface DocumentStatusView {
  id: string;
  status: string;
  scan_result: string | null;
  updated_at: string;
}

export interface WarrantyView {
  id: string;
  item_id: string;
  item_name: string;
  provider: string | null;
  start_date: string | null;
  end_date: string | null;
  terms: string | null;
  status: WarrantyStatus;
  days_remaining: number | null;
  document_ids: string[];
  created_at: string;
  updated_at: string;
}

export interface ReminderView {
  id: string;
  warranty_id: string;
  item_id: string;
  item_name: string;
  warranty_provider: string | null;
  warranty_end_date: string | null;
  offset_days: number;
  scheduled_for: string;
  status: string;
  delivered_at: string | null;
  read_at: string | null;
  cancelled_at: string | null;
  created_at: string;
  warranty_status: WarrantyStatus;
}

export interface ReminderListResponse {
  items: ReminderView[];
  unread_count: number;
}

export interface UpcomingWarrantyView {
  warranty_id: string;
  item_id: string;
  item_name: string;
  provider: string | null;
  end_date: string;
  days_remaining: number;
  status: WarrantyStatus;
}

export interface DashboardView {
  total_items: number;
  available_documents: number;
  active_warranties: number;
  expiring_soon_warranties: number;
  expired_warranties: number;
  unread_reminders: number;
  storage_used_bytes: number;
  storage_quota_bytes: number;
  upcoming: UpcomingWarrantyView[];
}

export interface ExportRequestView {
  id: string;
  status: string;
  size_bytes: number | null;
  expires_at: string | null;
  created_at: string;
  completed_at: string | null;
  download_url: string | null;
}

export interface DeleteAccountResponse {
  request_id: string;
  status: string;
  message: string;
}

export interface MessageResponse {
  message: string;
}

export interface ApiErrorBody {
  code: string;
  message: string;
  request_id: string;
  fields?: { field: string; message: string }[];
}
