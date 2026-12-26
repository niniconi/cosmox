# README

cosmox 的sdk

这个crate负责让客户端使用统一的接口调用cosmox后端

## build

```bash
cargo build --release
```

## 分页

带分页参数的查询方法（`user_query`、`user_query_devices`、`library_query`、`tag_query`、`tag_group_query`、`resource_query`、`plugin_query`、`scanner_task_query`、`search`）返回 `Vec<T>`，只包含当前页的数据。响应信封中的 `pagination`（`total_items`、`total_pages`、`current_page`、`page_size`、`next_page_url`、`prev_page_url`）目前被 SDK 丢弃；需要总数或翻页信息时请直接使用 HTTP 接口。
