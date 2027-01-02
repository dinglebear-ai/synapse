use super::*;

pub(super) fn schema(name: &str) -> Value {
    match name {
        "flux_docker_info" => fanout(
            "info",
            record(
                &[("host", string()), ("info", nullable(docker_info()))],
                &[],
            ),
            &[],
        ),
        "flux_docker_df" => fanout(
            "df",
            record(
                &[
                    ("host", string()),
                    (
                        "df",
                        nullable(vendor(
                            "SystemDataUsageResponse",
                            &[],
                            &[
                                ("LayersSize", integer()),
                                (
                                    "Images",
                                    array(vendor(
                                        "ImageSummary",
                                        &[],
                                        &[("Id", string()), ("Size", integer())],
                                    )),
                                ),
                                (
                                    "Containers",
                                    array(vendor(
                                        "ContainerSummary",
                                        &[],
                                        &[("Id", string()), ("SizeRw", integer())],
                                    )),
                                ),
                                (
                                    "Volumes",
                                    array(vendor(
                                        "Volume",
                                        &[],
                                        &[("Name", string()), ("Driver", string())],
                                    )),
                                ),
                                (
                                    "BuildCache",
                                    array(vendor(
                                        "BuildCache",
                                        &[],
                                        &[("ID", string()), ("Size", integer())],
                                    )),
                                ),
                            ],
                        )),
                    ),
                ],
                &[],
            ),
            &[],
        ),
        "flux_docker_images" => fanout("images", docker_image(), &[]),
        "flux_docker_networks" => fanout(
            "networks",
            vendor(
                "Network",
                &[("host", string())],
                &[
                    ("Id", string()),
                    ("Name", string()),
                    ("Driver", string()),
                    ("Scope", string()),
                    ("Internal", boolean()),
                    ("Labels", string_map()),
                    ("EnableIPv6", boolean()),
                ],
            ),
            &[],
        ),
        "flux_docker_volumes" => fanout(
            "volumes",
            vendor(
                "Volume",
                &[("host", string())],
                &[
                    ("Name", string()),
                    ("Driver", string()),
                    ("Mountpoint", string()),
                    ("Labels", string_map()),
                    ("Scope", string()),
                    ("Options", string_map()),
                ],
            ),
            &[],
        ),
        "flux_docker_pull" => record(
            &[
                ("host", string()),
                ("image", string()),
                ("pulled", boolean()),
                ("events", integer()),
                (
                    "progress",
                    array(nullable(vendor(
                        "CreateImageInfo",
                        &[],
                        &[
                            ("status", string()),
                            ("id", string()),
                            ("progress", string()),
                            ("error", string()),
                        ],
                    ))),
                ),
                ("truncated", boolean()),
                ("truncation", array(truncation())),
            ],
            &[],
        ),
        "flux_docker_build" => {
            command_result(&[("host", string()), ("tag", string()), ("context", string())])
        }
        "flux_docker_rmi" => record(
            &[
                ("host", string()),
                ("image", string()),
                (
                    "removed",
                    nullable(array(vendor(
                        "ImageDeleteResponseItem",
                        &[],
                        &[("Deleted", string()), ("Untagged", string())],
                    ))),
                ),
            ],
            &[],
        ),
        "flux_docker_prune" => record(
            &[
                ("host", string()),
                ("target", string()),
                (
                    "pruned",
                    record(
                        &[],
                        &[
                            (
                                "containers",
                                nullable(vendor(
                                    "ContainersPruneReport",
                                    &[],
                                    &[
                                        ("ContainersDeleted", strings()),
                                        ("SpaceReclaimed", integer()),
                                    ],
                                )),
                            ),
                            (
                                "images",
                                nullable(vendor(
                                    "ImagesPruneReport",
                                    &[],
                                    &[
                                        (
                                            "ImagesDeleted",
                                            array(vendor(
                                                "ImageDeleteResponseItem",
                                                &[],
                                                &[("Deleted", string()), ("Untagged", string())],
                                            )),
                                        ),
                                        ("SpaceReclaimed", integer()),
                                    ],
                                )),
                            ),
                            (
                                "volumes",
                                nullable(vendor(
                                    "VolumesPruneReport",
                                    &[],
                                    &[("VolumesDeleted", strings()), ("SpaceReclaimed", integer())],
                                )),
                            ),
                            (
                                "networks",
                                nullable(vendor(
                                    "NetworksPruneReport",
                                    &[],
                                    &[("NetworksDeleted", strings())],
                                )),
                            ),
                            (
                                "buildcache",
                                nullable(vendor(
                                    "BuildCachePruneReport",
                                    &[],
                                    &[("CachesDeleted", strings()), ("SpaceReclaimed", integer())],
                                )),
                            ),
                        ],
                    ),
                ),
            ],
            &[],
        ),
        _ => panic!("missing output contract for {name}"),
    }
}
