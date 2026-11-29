//! The extra outputs of a channel (`config_output_extra`).

use sqlx::{SqliteConnection, sqlite::SqlitePool};

use crate::{db::models::ExtraOutput, utils::errors::ProcessError};

/// The channel's extra outputs, in their order.
pub async fn select_extra_outputs(
    pool: &SqlitePool,
    channel: i32,
) -> Result<Vec<ExtraOutput>, ProcessError> {
    const QUERY: &str = "SELECT extra.* FROM config_output_extra extra
        JOIN config ON config.id = extra.config_id
        WHERE config.channel_id = $1
        ORDER BY extra.position, extra.id";

    Ok(sqlx::query_as(QUERY).bind(channel).fetch_all(pool).await?)
}

/// Saves `outputs` as the channel's extra outputs, in their order. Saved
/// ones keep their id, so their status goes on; those left out are deleted.
pub async fn replace_extra_outputs_on(
    connection: &mut SqliteConnection,
    channel: i32,
    outputs: &[ExtraOutput],
) -> Result<(), ProcessError> {
    let config_id: i32 = sqlx::query_scalar("SELECT id FROM config WHERE channel_id = $1")
        .bind(channel)
        .fetch_one(&mut *connection)
        .await?;
    let saved: Vec<i32> =
        sqlx::query_scalar("SELECT id FROM config_output_extra WHERE config_id = $1")
            .bind(config_id)
            .fetch_all(&mut *connection)
            .await?;

    for id in saved
        .iter()
        .filter(|id| !outputs.iter().any(|output| output.id == **id))
    {
        sqlx::query("DELETE FROM config_output_extra WHERE id = $1")
            .bind(id)
            .execute(&mut *connection)
            .await?;
    }

    for (position, output) in outputs.iter().enumerate() {
        if output.id > 0 && !saved.contains(&output.id) {
            return Err(ProcessError::Custom(format!(
                "Extra output {} does not belong to this channel",
                output.id
            )));
        }

        let query = if output.id > 0 {
            "UPDATE config_output_extra SET position = $2, enabled = $3, label = $4, mode = $5,
                stream_url = $6, stream_type = $7, stream_format = $8, hls_folder = $9,
                hls_playlist_name = $10, hls_segment_duration = $11, hls_list_size = $12,
                hls_variants = $13, own_encoding = $14, width = $15, height = $16,
                video_codec = $17, video_options = $18, audio_codec = $19, audio_options = $20,
                audio_bitrate = $21, audio_sample_rate = $22, protocol_options = $23,
                muxer_options = $24, metadata_options = $25, scte35 = $26
            WHERE id = $1 AND config_id = $27"
        } else {
            "INSERT INTO config_output_extra (position, enabled, label, mode, stream_url,
                stream_type, stream_format, hls_folder, hls_playlist_name, hls_segment_duration,
                hls_list_size, hls_variants, own_encoding, width, height, video_codec,
                video_options, audio_codec, audio_options, audio_bitrate, audio_sample_rate,
                protocol_options, muxer_options, metadata_options, scte35, config_id)
            VALUES ($2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                $18, $19, $20, $21, $22, $23, $24, $25, $26, $27)"
        };

        sqlx::query(query)
            .bind(output.id)
            .bind(position as i64)
            .bind(output.enabled)
            .bind(&output.label)
            .bind(&output.mode)
            .bind(&output.stream_url)
            .bind(&output.stream_type)
            .bind(&output.stream_format)
            .bind(&output.hls_folder)
            .bind(&output.hls_playlist_name)
            .bind(output.hls_segment_duration)
            .bind(output.hls_list_size)
            .bind(&output.hls_variants)
            .bind(output.own_encoding)
            .bind(output.width)
            .bind(output.height)
            .bind(&output.video_codec)
            .bind(&output.video_options)
            .bind(&output.audio_codec)
            .bind(&output.audio_options)
            .bind(output.audio_bitrate)
            .bind(output.audio_sample_rate)
            .bind(&output.protocol_options)
            .bind(&output.muxer_options)
            .bind(&output.metadata_options)
            .bind(output.scte35)
            .bind(config_id)
            .execute(&mut *connection)
            .await?;
    }

    Ok(())
}
